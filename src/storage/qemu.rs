use anyhow::Result;
use std::{env, path::PathBuf};
use crate::command::{path, run};

/* Xác định vị trí của qemu-img */
fn executable() -> PathBuf {
    if let Some(value) = env::var_os("QEMU_IMG_PATH") {
        return PathBuf::from(value);
    }

    #[cfg(target_os = "windows")]
    {
        let default = PathBuf::from(r"C:\Program Files\qemu\qemu-img.exe");
        if default.is_file() {
            return default;
        }
        PathBuf::from("qemu-img.exe")
    }

    #[cfg(not(target_os = "windows"))]
    {
        PathBuf::from("qemu-img")
    }
}

/* 	Thực thi các lệnh xử lý virtual disk */
pub(super) fn execute(args: &[&str]) -> Result<String> {
    run(path(&executable())?, args)
}