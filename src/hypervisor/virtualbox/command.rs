use anyhow::Result;
use std::path::Path;
use crate::command::{path, run};

pub(super) fn execute(program: &Path, args: &[&str]) -> Result<String> {
    run(path(program)?, args)
}