use anyhow::Result;
use sysinfo::{Networks, System};
use uuid::Uuid;
use crate::{compute::Inventory, host, hypervisor};
use crate::bootstrap::Runtime;
use crate::host::HostInfo;
use crate::hypervisor::{Hypervisor, VmState};
use super::model::{Batch, WriteRequest};

const MIB: f64 = 1048576.0;
const GIB: f64 = 1073741824.0;

pub(super) fn collect(runtime: &Runtime, provider_id: Uuid, timestamp: i64, system: &mut System, networks: &mut Networks, inventory_up: &mut Option<bool>) -> Result<WriteRequest> {
    system.refresh_cpu_usage();
    networks.refresh(true);

    let info = host::info(&runtime.data_dir.join("instances"))?;
    let mut batch = Batch::new(provider_id, timestamp);

    batch.add("cockpit_agent_up", 1.0);
    batch.add("cockpit_host_cpu_logical_cores", info.cpu_cores as f64);
    batch.add("cockpit_host_cpu_usage_ratio", system.global_cpu_usage() as f64 / 100.0);
    batch.add("cockpit_host_memory_total_bytes", info.memory_total_mib as f64 * MIB);
    batch.add("cockpit_host_memory_used_bytes", info.memory_used_mib as f64 * MIB);
    batch.add("cockpit_host_memory_available_bytes", info.memory_available_mib as f64 * MIB);
    batch.add("cockpit_host_disk_total_bytes", info.disk_total_bytes as f64);
    batch.add("cockpit_host_disk_available_bytes", info.disk_available_bytes as f64);
    batch.add("cockpit_host_uptime_seconds", info.uptime_seconds as f64);

    if let Some(cores) = info.physical_cpu_cores {
        batch.add("cockpit_host_cpu_physical_cores", cores as f64);
    }

    for (name, data) in networks.iter() {
        if name.is_empty() {
            continue;
        }

        batch.add_with_labels("cockpit_host_network_receive_bytes_total", data.total_received() as f64, &[("interface", name.as_str())]);
        batch.add_with_labels("cockpit_host_network_transmit_bytes_total", data.total_transmitted() as f64, &[("interface", name.as_str())]);
    }

    let driver = hypervisor::detect_with_tools(&runtime.tools).and_then(|driver| {
        driver.check()?;
        Ok(driver)
    });

    batch.add("cockpit_hypervisor_up", if driver.is_ok() { 1.0 } else { 0.0 });

    match driver.and_then(|driver| collect_inventory(runtime, &info, driver.as_ref(), &mut batch)) {
        Ok(()) => {
            batch.add("cockpit_agent_inventory_up", 1.0);
            match *inventory_up {
                None => eprintln!("[INFO] [Monitoring/Collector] Inventory collection initialized"),
                Some(false) => eprintln!("[INFO] [Monitoring/Collector] Inventory collection recovered"),
                Some(true) => (),
            }
            *inventory_up = Some(true);
        }
        Err(error) => {
            batch.add("cockpit_agent_inventory_up", 0.0);
            if *inventory_up != Some(false) {
                eprintln!("[WARN] [Monitoring/Collector] Cannot collect inventory: {error:#}");
            }
            *inventory_up = Some(false);
        }
    }
    Ok(batch.finish())
}

fn collect_inventory(runtime: &Runtime, host: &HostInfo, driver: &dyn Hypervisor, batch: &mut Batch) -> Result<()> {
    let config = runtime.config.resource()?;
    let inventory = Inventory::read(&runtime.data_dir, driver, config.capacity(host)?, &config.policy)?;

    let resources = inventory.resources;
    let instances = inventory.instances;

    batch.add("cockpit_provider_storage_pool_bytes", resources.capacity.disk_gib as f64 * GIB);

    for (state, value) in [
        ("allocatable", resources.allocatable),
        ("allocated", resources.allocated),
        ("available", resources.available),
        ("overallocated", resources.overallocated),
    ] {
        batch.add_with_labels("cockpit_provider_vcpus", value.vcpus as f64, &[("state", state)]);
        batch.add_with_labels("cockpit_provider_memory_bytes", value.memory_mib as f64 * MIB, &[("state", state)]);
        batch.add_with_labels("cockpit_provider_disk_bytes", value.disk_gib as f64 * GIB, &[("state", state)]);
    }

    batch.add("cockpit_provider_vm_count", instances.len() as f64);
    batch.add("cockpit_provider_vm_running_count", instances.iter().filter(|vm| vm.state == VmState::Running).count() as f64);
    batch.add("cockpit_provider_vm_stopped_count", instances.iter().filter(|vm| vm.state == VmState::Stopped).count() as f64);
    batch.add("cockpit_provider_vm_missing_count", instances.iter().filter(|vm| vm.state == VmState::Missing).count() as f64);
    batch.add("cockpit_provider_vm_other_count", instances.iter().filter(|vm| vm.state == VmState::Other).count() as f64);
    batch.add("cockpit_provider_vm_incomplete_count", instances.iter().filter(|vm| !vm.record.provisioning_complete).count() as f64);
    batch.add("cockpit_provider_image_count", inventory.image_count as f64);

    Ok(())
}