use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{env, fs, path::PathBuf};
use std::path::Path;
use crate::host::HostInfo;
use crate::resource::{HostCapacity, ResourcePolicy};
use crate::{remote, storage};

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub data_dir: Option<PathBuf>,
    pub vbox_manage: Option<PathBuf>,
    pub qemu_img: Option<PathBuf>,
    pub iso_generator: Option<PathBuf>,
    pub image_server: Option<String>,
    pub control_plane_url: Option<String>,
    pub prometheus_url: Option<String>,
    pub monitoring_provider_id: Option<uuid::Uuid>,
    pub guest_prometheus_url: Option<String>,
    pub guest_allow_host_loopback: bool,
    resource: Option<ResourceConfig>,
    pub enrollment_token: Option<String>,
    pub metrics_token: Option<String>,
    pub guest_metrics_token: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ResourceConfig {
    pub storage_pool_gib: u64,
    #[serde(default)]
    pub policy: ResourcePolicy,
}

impl Config {

    pub(crate) fn resource(&self) -> Result<&ResourceConfig> {
        let config = self.resource.as_ref().context("Missing resource in agent.json")?;
        ensure!(config.storage_pool_gib > 0, "Invalid storage pool");
        config.policy.validate()?;
        Ok(config)
    }

    pub fn prometheus_url(&self) -> Result<&str> {
        let server = self.prometheus_url.as_deref().context("Missing prometheus_url in agent.json")?;
        ensure!(!server.trim().is_empty(), "Invalid Prometheus URL");
        Ok(server.trim())
    }

    pub fn control_plane_url(&self) -> Result<&str> {
        let server = self.control_plane_url.as_deref().context("Missing control_plane_url in agent.json")?;
        ensure!(!server.trim().is_empty(), "Invalid Control Plane URL");
        Ok(server.trim())
    }

    pub fn monitoring_provider_id(&self, root: &Path) -> Result<uuid::Uuid> {
        if let Some(id) = remote::provider_id_if_registered(root)? {
            return Ok(id);
        }
        let id = self.monitoring_provider_id.context("Missing monitoring_provider_id")?;
        ensure!(!id.is_nil(), "Invalid monitoring Provider ID");
        Ok(id)
    }

    pub fn guest_monitoring(&self, root: &Path) -> Result<crate::cloudinit::GuestMonitoringConfig> {
        let provider_id = self.monitoring_provider_id(root)?;
        let prometheus_url = self.guest_prometheus_url.clone().context("Missing guest_prometheus_url")?;

        let bearer_token = self.guest_metrics_token();

        Ok(crate::cloudinit::GuestMonitoringConfig {
            provider_id,
            prometheus_url,
            bearer_token,
            allow_host_loopback: self.guest_allow_host_loopback,
        })
    }

    pub fn enrollment_token(&self) -> Result<String> {
        let token = self.enrollment_token.clone().or_else(|| env::var("COCKPIT_ENROLLMENT_TOKEN").ok()).context("Missing enrollment token")?;
        ensure!(!token.trim().is_empty(), "Invalid enrollment token");
        Ok(token)
    }

    pub fn metrics_token(&self) -> Option<String> {
        self.metrics_token.clone().or_else(|| env::var("COCKPIT_METRICS_TOKEN").ok())
    }

    pub fn guest_metrics_token(&self) -> Option<String> {
        self.guest_metrics_token.clone().or_else(|| env::var("COCKPIT_GUEST_METRICS_TOKEN").ok())
    }
}

impl ResourceConfig {
    pub fn capacity(&self, host: &HostInfo) -> Result<HostCapacity> {
        let requested = storage::gib_to_bytes(self.storage_pool_gib)?;
        let total_gib = host.disk_total_bytes as f64 / 1024f64.powi(3);

        ensure!(requested <= host.disk_total_bytes, "Storage pool exceeds filesystem capacity: configured {} GiB, total {:.2} GiB", self.storage_pool_gib, total_gib);

        Ok(HostCapacity {
            logical_cpus: host.cpu_cores,
            memory_mib: host.memory_total_mib,
            disk_gib: self.storage_pool_gib,
        })
    }
}

pub fn load_config() -> Result<(Config, PathBuf)> {
    let explicit = env::var_os("AGENT_CONFIG");
    let path = explicit.clone().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("agent.json"));
    let path = std::path::absolute(path)?;

    let config = match fs::read(&path) {
        Ok(data) => {
            let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data);
            serde_json::from_slice(data).with_context(|| format!("Invalid config: {}", path.display()))?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && explicit.is_none() => Config::default(),
        Err(error) => return Err(error).with_context(|| format!("Cannot read {}", path.display())),
    };

    let directory = path.parent().context("Invalid config directory")?;
    Ok((config, directory.to_path_buf()))
}