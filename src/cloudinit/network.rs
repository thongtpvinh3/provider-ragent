/***
    Chịu trách nhiệm sinh cấu hình network bên trong Guest OS
 */
use anyhow::Result;
use serde_json::json;
use super::model::NetworkConfig;

pub(super) fn generate(config: &NetworkConfig) -> Result<Option<String>> {
    match config {
        NetworkConfig::Auto => Ok(None),

        NetworkConfig::Dhcp { mac_address } => {
            let network = json!({
                "version": 2,
                "ethernets": {
                    "primary": {
                        "match": {
                            "macaddress": mac_address.to_ascii_lowercase()
                        },
                        "dhcp4": true
                    }
                }
            });

            Ok(Some(serde_json::to_string_pretty(&network)?))
        }
    }
}