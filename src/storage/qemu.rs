use anyhow::Result;
use std::path::Path;
use crate::command::{path, run};

/* 	Thực thi các lệnh xử lý virtual disk */
pub(super) fn execute(program: &Path, args: &[&str]) -> Result<String> {
    run(path(program)?, args)
}