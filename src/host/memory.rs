use sysinfo::System;

const MIB: u64 = 1024 * 1024;

pub(super) struct MemoryInfo {
    pub total_mib: u64,
    pub used_mib: u64,
    pub available_mib: u64,
}

pub(super) fn info(system: &System) -> MemoryInfo {
    MemoryInfo {
        total_mib: system.total_memory() / MIB,
        used_mib: system.used_memory() / MIB,
        available_mib: system.available_memory() / MIB,
    }
}