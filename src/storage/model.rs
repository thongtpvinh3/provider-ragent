use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiskFormat {
    Qcow2,
    Vdi,
}

impl DiskFormat {

    /* Chuyển enum thành tên định dạng của QEMU */
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Qcow2 => "qcow2",
            Self::Vdi => "vdi",
        }
    }

    /* 	Xác định tên file disk tương ứng */
    pub fn file_name(&self) -> &'static str {
        match self {
            Self::Qcow2 => "disk.qcow2",
            Self::Vdi => "disk.vdi",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskInfo {
    pub format: DiskFormat, // Định nghĩa định dạng virtual disk
    pub virtual_size_bytes: u64, // dung lượng thiết bị lưu trữ được cung cấp cho Guest OS
    pub actual_size_bytes: Option<u64>, // dung lượng mà disk image chiếm trên filesystem của Host
}