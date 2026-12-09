use serde::{Deserialize, Serialize};
use std::fmt;

/* Định dạng Base Image */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Qcow2,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageCapabilities {
    pub cloud_init: bool,
    pub node_exporter: bool,
    pub grafana_alloy: bool,
    #[serde(default)]
    pub tailcat: bool,
}

impl ImageCapabilities {
    pub fn supports_monitoring(&self) -> bool {
        self.cloud_init && self.node_exporter && self.grafana_alloy
    }
}

#[derive(Debug)]
pub(crate) struct UnsupportedImageCapabilities(pub String);

impl fmt::Display for UnsupportedImageCapabilities {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Image {} does not support required guest monitoring", self.0)
    }
}

impl std::error::Error for UnsupportedImageCapabilities {}

/* 	Thông tin mô tả image */
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageDetails {
    pub name: String,
    pub os: String,
    pub architecture: String,
    #[serde(default)]
    pub description: String,
}

/* Dữ liệu đầu vào khi import */
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportImageRequest {
    pub id: String,
    pub details: ImageDetails,
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub capabilities: ImageCapabilities,
}

/* Toàn bộ thông tin Image được lưu trữ */
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageMetadata {
    pub id: String,
    pub details: ImageDetails,
    pub format: ImageFormat,
    pub file_size_bytes: u64,
    pub virtual_size_bytes: u64,
    pub sha256: String,
    pub created_at: u64, // Thời điểm import theo Unix Timestamp, đơn vị giây
    #[serde(default)]
    pub capabilities: ImageCapabilities,
}

impl ImageMetadata {
    pub(crate) fn ensure_monitoring(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.capabilities.supports_monitoring(), UnsupportedImageCapabilities(self.id.clone()));
        Ok(())
    }
}

/* Metadata nhận từ File Server */
#[derive(Debug, Deserialize)]
pub(super) struct RemoteImage {
    pub id: String,
    #[serde(flatten)]
    pub details: ImageDetails,
    pub file: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub capabilities: ImageCapabilities,
}

/* 	Kết quả đồng bộ */
#[derive(Debug, Default, Serialize)]
pub struct SyncReport {
    pub imported: Vec<String>,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}