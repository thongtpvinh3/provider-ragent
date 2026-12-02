use anyhow::{ensure, Context, Result};
use std::time::Duration;
use super::model::{NetworkCounters, NetworkRate};

pub fn calculate_rate(previous: NetworkCounters, current: NetworkCounters, elapsed: Duration) -> Result<NetworkRate> {
    let seconds = elapsed.as_secs_f64();
    ensure!(seconds > 0.0, "Invalid measurement interval");

    let rx = current.rx_bytes.checked_sub(previous.rx_bytes).context("RX counter reset")?;
    let tx = current.tx_bytes.checked_sub(previous.tx_bytes).context("TX counter reset")?;

    let rx_bytes_per_second = rx as f64 / seconds;
    let tx_bytes_per_second = tx as f64 / seconds;

    Ok(NetworkRate {
        rx_bytes_per_second,
        tx_bytes_per_second,
        rx_mbps: rx_bytes_per_second * 8.0 / 1_000_000.0,
        tx_mbps: tx_bytes_per_second * 8.0 / 1_000_000.0,
    })
}