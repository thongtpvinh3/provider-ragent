/***
    Chịu trách nhiệm sinh cấu hình khởi tạo hệ điều hành
 */
use anyhow::Result;
use serde_json::json;
use std::collections::BTreeSet;
use super::model::CloudInitConfig;
use super::monitoring;

pub(super) fn generate(config: &CloudInitConfig) -> Result<String> {
    let mut packages: BTreeSet<String> = config.packages.iter().cloned().collect();
    let mut commands: Vec<Vec<String>> = Vec::new();
    let mut files = Vec::new();

    if let Some(remote) = &config.guest_monitoring {
        files.push(json!({
            "path": "/etc/alloy/config.alloy",
            "owner": "root:root",
            "permissions": "0644",
            "content": monitoring::alloy_config(config, remote)?
        }));

        commands.extend(monitoring::golden_commands());
    } else if config.install_monitoring {
        packages.insert(monitoring::package(config.guest_os).to_string());
        commands.extend(monitoring::commands(config.guest_os));
    }

    let userdata = json!({
        "hostname": config.hostname,
        "preserve_hostname": false,
        "manage_etc_hosts": true,
        "users": ["default"],
        "disable_root": true,
        "ssh_pwauth": false,
        "ssh_deletekeys": true,
        "ssh_authorized_keys": config.ssh_public_keys.iter().map(|key| key.trim()).collect::<Vec<_>>(),
        "package_update": !packages.is_empty(),
        "package_upgrade": false,
        "package_reboot_if_required": false,
        "packages": packages,
        "growpart": {
            "mode": if config.grow_root { "auto" } else { "off" },
            "devices": ["/"]
        },
        "resize_rootfs": config.grow_root,
        "write_files": files,
        "runcmd": commands
    });

    Ok(format!("#cloud-config\n{}\n", serde_json::to_string_pretty(&userdata)?))
}