use sysinfo::System;

pub(super) struct CpuInfo {
    pub model: Option<String>,
    pub logical_cores: u32,
    pub physical_cores: Option<u32>,
}

pub(super) fn info(system: &System) -> CpuInfo {
    CpuInfo {
        model: system.cpus().first().map(|cpu| cpu.brand().to_string()).filter(|name| !name.is_empty()),
        logical_cores: system.cpus().len() as u32,
        physical_cores: system.physical_core_count().map(|count| count as u32),
    }
}