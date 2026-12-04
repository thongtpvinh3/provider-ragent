use anyhow::{ensure, Context, Result};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

pub fn check_tcp(address: SocketAddr, timeout: Duration) -> Result<()> {
    ensure!(!timeout.is_zero(), "Invalid connection timeout");

    let started = Instant::now();
    eprintln!("[INFO] [Network] Checking TCP connectivity to {address}, timeout: {} ms", timeout.as_millis());

    match TcpStream::connect_timeout(&address, timeout) {
        Ok(_) => {
            eprintln!("[INFO] [Network] TCP endpoint {address} reachable in {} ms", started.elapsed().as_millis());
            Ok(())
        }
        Err(error) => {
            eprintln!("[WARN] [Network] TCP connection to {address} failed after {} ms: {error}", started.elapsed().as_millis());
            Err(error).with_context(|| format!("Cannot connect to {address}"))
        }
    }
}