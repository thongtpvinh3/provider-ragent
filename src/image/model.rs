use serde::{Deserialize, Serialize};

/* Định dạng Base Image */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    Qcow2,
}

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
}

/* 	Kết quả đồng bộ */
#[derive(Debug, Default, Serialize)]
pub struct SyncReport {
    pub imported: Vec<String>,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}