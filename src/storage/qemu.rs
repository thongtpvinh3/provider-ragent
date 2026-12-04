use anyhow::Result;
use std::path::Path;
use crate::command::{path, run_with_timeout, qemu_timeout};

/* 	Thực thi các lệnh xử lý virtual disk */
pub(super) fn execute(program: &Path, args: &[&str]) -> Result<String> {
    run_with_timeout(path(program)?, args, qemu_timeout(args))
}