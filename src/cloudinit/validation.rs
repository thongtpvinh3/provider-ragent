use anyhow::{ensure, Result};
use ssh_key::PublicKey;
use super::model::{CloudInitConfig, NetworkConfig};

/* Kiểm tra toàn bộ CloudInitConfig */
pub fn validate(config: &CloudInitConfig) -> Result<()> {
    ensure!(!config.instance_id.is_nil(), "Invalid instance ID");
    ensure!(!config.guest_os.trim().is_empty() && config.guest_os.len() <= 64, "Invalid Guest OS");
    ensure!(!config.guest_os.chars().any(char::is_control), "Invalid Guest OS");

    validate_hostname(&config.hostname)?;

    ensure!(!config.ssh_public_keys.is_empty(), "SSH public key is required");
    ensure!(config.ssh_public_keys.len() <= 32, "Too many SSH public keys");

    for key in &config.ssh_public_keys {
        validate_ssh_key(key)?;
    }

    ensure!(config.packages.len() <= 128, "Too many packages");

    for package in &config.packages {
        validate_package(package)?;
    }

    if let NetworkConfig::Dhcp { mac_address } = &config.network {
        validate_mac(mac_address)?;
    }

    if let Some(monitoring) = &config.guest_monitoring {
        super::monitoring::validate_remote_write(monitoring)?;
    }

    if let Some(tailcat) = &config.guest_tailcat {
        super::tailcat::validate(tailcat)?;
    }

    Ok(())
}

/* 	Kiểm tra hostname */
fn validate_hostname(hostname: &str) -> Result<()> {
    ensure!(!hostname.is_empty() && hostname.len() <= 63, "Invalid hostname");
    ensure!(!hostname.starts_with('-') && !hostname.ends_with('-'), "Invalid hostname");
    ensure!(hostname.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'), "Invalid hostname");
    Ok(())
}

/* Phân tích SSH Public Key */
fn validate_ssh_key(key: &str) -> Result<()> {
    ensure!(key.len() <= 16384, "SSH public key is too long");
    ensure!(!key.chars().any(char::is_control), "Invalid SSH public key");
    PublicKey::from_openssh(key.trim())?;
    Ok(())
}

/* Kiểm tra tên package */
fn validate_package(package: &str) -> Result<()> {
    ensure!((2..=128).contains(&package.len()), "Invalid package name");
    ensure!(package.as_bytes()[0].is_ascii_alphanumeric(), "Invalid package name");
    ensure!(package.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.')), "Invalid package name");
    Ok(())
}

/* Kiểm tra địa chỉ MAC của cạc mạng */
fn validate_mac(mac: &str) -> Result<()> {
    let parts: Vec<&str> = mac.split(':').collect();

    ensure!(parts.len() == 6, "Invalid MAC address");
    ensure!(parts.iter().all(|part| part.len() == 2 && part.bytes().all(|c| c.is_ascii_hexdigit())), "Invalid MAC address");

    let bytes: Vec<u8> = parts.iter().map(|part| u8::from_str_radix(part, 16)).collect::<std::result::Result<_, _>>()?;

    ensure!(bytes.iter().any(|value| *value != 0), "Invalid zero MAC address");
    ensure!(bytes[0] & 1 == 0, "Multicast MAC address is not allowed");
    Ok(())
}