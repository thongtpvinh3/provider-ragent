use anyhow::Result;
use std::{env, path::PathBuf};
use crate::command::{path, run};

fn executable() -> PathBuf {
    if let Some(value) = env::var_os("VBOX_MANAGE_PATH") {
        return PathBuf::from(value);
    }

    let default = PathBuf::from(r"C:\Program Files\Oracle\VirtualBox\VBoxManage.exe");

    if default.is_file() {
        return default;
    }

    PathBuf::from("VBoxManage.exe")
}

pub(super) fn execute(args: &[&str]) -> Result<String> {
    run(path(&executable())?, args)
}