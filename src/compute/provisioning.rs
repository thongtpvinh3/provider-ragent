use anyhow::{ensure, Result};
use uuid::Uuid;
use crate::{cloudinit, network, storage};
use crate::cloudinit::{CloudInitConfig, GuestOs};
use crate::hypervisor::{HypervisorType, VmState};
use super::model::{CreateVmRequest, VmRecord, VirtualMachine};
use super::service::Agent;

impl Agent {
    pub fn create(&mut self, request: CreateVmRequest) -> Result<VirtualMachine> {
        let id = Uuid::new_v4();
        let image = self.images.get(&request.image)?;

        let mut config = CloudInitConfig::new(id, request.name.clone(), request.ssh_public_key.clone());

        config.guest_os = match image.details.os.to_ascii_lowercase().as_str() {
            "ubuntu" => GuestOs::Ubuntu,
            "debian" => GuestOs::Debian,
            _ => anyhow::bail!("Unsupported Guest OS: {}", image.details.os),
        };

        config.packages = request.packages.clone();
        cloudinit::validate(&config)?;

        ensure!(image.details.architecture == "x86_64", "Unsupported image architecture");
        ensure!(storage::gib_to_bytes(request.resources.disk_gib)? >= image.virtual_size_bytes, "Requested disk is smaller than image");

        self.check_resources(request.resources, None)?;

        let format = self.driver.disk_format();
        storage::check_space(fs2::available_space(&self.root().join("instances"))?, request.resources.disk_gib, format)?;

        if !request.port_forwards.is_empty() {
            ensure!(self.driver.kind() == HypervisorType::VirtualBox, "Port forwarding is supported only on VirtualBox");

            for (index, rule) in request.port_forwards.iter().enumerate() {
                network::validate_rule(rule)?;

                ensure!(!request.port_forwards[..index].iter().any(|other| {
                    other.name == rule.name || (other.host_ip == rule.host_ip && other.host_port == rule.host_port)
                }), "Duplicate forwarding rule");

                self.check_forward_port(None, rule)?;
            }
        }

        self.driver.check()?;
        self.images.verify(&request.image)?;

        let source = self.images.resolve(&request.image)?;
        network::prepare(self.driver.as_ref(), request.network)?;

        ensure!(self.driver.state(id)? == VmState::Missing, "VM UUID collision");

        let mut record = VmRecord { id, request, provisioning_complete: false };
        let dir = self.repository.create(&record)?;
        let mut define_attempted = false;

        let provision = (|| -> Result<()> {
            let seed = cloudinit::prepare(&dir, &config)?;
            let disk = storage::prepare(&source, &dir, record.request.resources.disk_gib, format)?;

            define_attempted = true;
            self.driver.define(id, record.request.resources, &disk, &seed, &dir)?;

            for rule in &record.request.port_forwards {
                network::add(self.driver.as_ref(), id, rule)?;
            }

            record.provisioning_complete = true;
            self.repository.save(&record)
        })();

        if let Err(error) = provision {
            return match self.rollback_provisioning(id, define_attempted) {
                Ok(()) => Err(error.context(format!("Provisioning failed for VM {id}; rollback completed"))),
                Err(rollback) => Err(error.context(format!("Provisioning failed for VM {id}; rollback failed: {rollback:#}"))),
            };
        }

        self.get(id).map_err(|error| error.context(format!("VM {id} created; state query failed")))
    }

    pub(super) fn rollback_provisioning(&self, id: Uuid, define_attempted: bool) -> Result<()> {
        if define_attempted {
            match self.driver.state(id)? {
                VmState::Missing => (),
                VmState::Stopped => self.driver.delete(id)?,
                _ => anyhow::bail!("Cannot safely roll back active or unknown VM state"),
            }
        }

        self.repository.delete(id)
    }
}