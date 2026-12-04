use anyhow::Result;
use std::path::Path;
use crate::command::{path, run_with_timeout, DEFAULT_TIMEOUT, EXTENDED_TIMEOUT};

pub(super) fn execute(program: &Path, args: &[&str]) -> Result<String> {
    let timeout = match args.first().copied() {
        Some("unregistervm") => EXTENDED_TIMEOUT,
        _ => DEFAULT_TIMEOUT,
    };
    run_with_timeout(path(program)?, args, timeout)
}