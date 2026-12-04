use anyhow::{ensure, Context, Result};
use std::net::{SocketAddrV4, TcpListener};
use uuid::Uuid;
use crate::hypervisor::VmState;
use crate::network::{self, NetworkInfo, PortForwardRule};
use super::service::Agent;

impl Agent {
    pub fn network_info(&self, id: Uuid) -> Result<NetworkInfo> {
        self.repository.find(id)?;
        network::info(self.driver.as_ref(), id)
    }

    pub fn tcp_endpoints(&self, id: Uuid, guest_port: u16) -> Result<Vec<SocketAddrV4>> {
        self.repository.find(id)?;
        network::tcp_endpoints(self.driver.as_ref(), id, guest_port)
    }

    pub(crate) fn check_forward_port(&self, exclude: Option<Uuid>, rule: &PortForwardRule) -> Result<()> {
        for record in self.repository.find_all()? {
            if Some(record.id) == exclude || self.driver.state(record.id)? == VmState::Missing {
                continue;
            }
            let rules = self.driver.port_forwards(record.id)?;
            ensure!(!rules.iter().any(|other| other.host_ip == rule.host_ip && other.host_port == rule.host_port), "Host port already configured for VM {}", record.id);
        }

        let address = SocketAddrV4::new(rule.host_ip, rule.host_port);
        TcpListener::bind(address).with_context(|| format!("Host endpoint {address} is unavailable"))?;

        Ok(())
    }

    pub fn add_port_forward(&mut self, id: Uuid, rule: &PortForwardRule) -> Result<()> {
        eprintln!("[INFO] [Compute] Adding port forwarding for VM {id}");
        eprintln!("[INFO] [Compute] {}:{} -> Guest TCP {}", rule.host_ip, rule.host_port, rule.guest_port);
        let record = self.repository.find(id)?;
        ensure!(record.provisioning_complete, "VM provisioning incomplete");
        network::validate_rule(rule)?;
        self.check_forward_port(Some(id), rule)?;
        network::add(self.driver.as_ref(), id, rule)?;
        eprintln!("[INFO] [Compute] Port forwarding added for VM {id}");
        Ok(())
    }

    pub fn remove_port_forward(&mut self, id: Uuid, name: &str) -> Result<()> {
        eprintln!("[INFO] [Compute] Removing port forwarding {name:?} from VM {id}");
        self.repository.find(id)?;
        network::remove(self.driver.as_ref(), id, name)?;
        eprintln!("[INFO] [Compute] Port forwarding removed from VM {id}");
        Ok(())
    }
}