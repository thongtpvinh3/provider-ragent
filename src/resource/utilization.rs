/***
    Chịu trách nhiệm tính mức độ sử dụng tài nguyên trong quá trình VM hoạt động.
 */

use anyhow::{ensure, Context, Result};
use std::time::Duration;

pub fn cpu_usage(previous_ns: u64, current_ns: u64, elapsed: Duration, vcpus: u32) -> Result<f64> {
    ensure!(vcpus > 0, "Invalid vCPU count");
    ensure!(!elapsed.is_zero(), "Invalid measurement interval");

    let delta = current_ns.checked_sub(previous_ns).context("CPU counter reset")?;
    let cpu_seconds = delta as f64 / 1_000_000_000.0;
    let total_seconds = elapsed.as_secs_f64() * vcpus as f64;

    Ok(cpu_seconds / total_seconds * 100.0)
}

pub fn memory_usage(used_mib: u64, allocated_mib: u64) -> Result<f64> {
    ensure!(allocated_mib > 0, "Invalid allocated memory");
    Ok(used_mib as f64 / allocated_mib as f64 * 100.0)
}