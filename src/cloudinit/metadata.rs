use anyhow::Result;
use serde_json::json;
use super::model::CloudInitConfig;

pub(super) fn generate(config: &CloudInitConfig) -> Result<String> {
    let metadata = json!({
        "instance-id": config.instance_id.to_string(),
        "local-hostname": config.hostname
    });

    Ok(serde_json::to_string_pretty(&metadata)?)
}