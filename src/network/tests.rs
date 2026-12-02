use super::*;
use std::{net::Ipv4Addr, time::Duration};

#[test]
fn test_forward_rule() {
    let mut rule = PortForwardRule {
        name: "metrics".into(),
        host_ip: Ipv4Addr::LOCALHOST,
        host_port: 19101,
        guest_port: 9100,
    };

    assert!(validate_rule(&rule).is_ok());

    rule.host_port = 0;
    assert!(validate_rule(&rule).is_err());
}

#[test]
fn test_network_rate() {
    let previous = NetworkCounters { rx_bytes: 0, tx_bytes: 0 };
    let current = NetworkCounters { rx_bytes: 10_000_000, tx_bytes: 5_000_000 };

    let rate = calculate_rate(previous, current, Duration::from_secs(2)).unwrap();

    assert_eq!(rate.rx_mbps, 40.0);
    assert_eq!(rate.tx_mbps, 20.0);
}