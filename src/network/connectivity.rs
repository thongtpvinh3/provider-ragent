use anyhow::{ensure, Context, Result};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

pub fn check_tcp(address: SocketAddr, timeout: Duration) -> Result<()> {
    ensure!(!timeout.is_zero(), "Invalid connection timeout");

    TcpStream::connect_timeout(&address, timeout)
        .with_context(|| format!("Cannot connect to {address}"))?;

    Ok(())
}