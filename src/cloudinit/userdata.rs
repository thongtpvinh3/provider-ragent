/***
    Chịu trách nhiệm sinh cấu hình khởi tạo hệ điều hành
 */
use anyhow::Result;
use serde_json::json;
use std::collections::BTreeSet;
use super::model::CloudInitConfig;
use super::monitoring;
use super::tailcat;

pub(super) fn generate(config: &CloudInitConfig) -> Result<String> {
    let packages: BTreeSet<String> = config.packages.iter().cloned().collect();
    let mut commands = Vec::new();
    let mut files = Vec::new();

    if let Some(remote) = &config.guest_monitoring {
        files.push(json!({
            "path": monitoring::ALLOY_CONFIG,
            "owner": "root:alloy",
            "permissions": "0640",
            "content": monitoring::alloy_config(config, remote)?
        }));

        if let Some(token) = &remote.bearer_token {
            files.push(json!({
                "path": monitoring::TOKEN_FILE,
                "owner": "root:alloy",
                "permissions": "0640",
                "content": token
            }));
        }

        commands.extend(monitoring::commands());
    }

    if let Some(remote) = &config.guest_tailcat {
        eprintln!("[INFO] [CloudInit] Generating Tailcat configuration for VM {}", config.instance_id);
        files.extend(tailcat::files(remote));
        commands.extend(tailcat::commands());
        eprintln!("[INFO] [CloudInit] Tailcat configuration generated");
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