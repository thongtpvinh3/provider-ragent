use super::*;
use std::time::Duration;

fn host() -> HostCapacity {
    HostCapacity {
        logical_cpus: 16,
        memory_mib: 32768,
        disk_gib: 500,
    }
}

fn policy() -> ResourcePolicy {
    ResourcePolicy {
        cpu_overcommit: 2,
        reserved_logical_cpus: 2,
        reserved_memory_mib: 4096,
        reserved_disk_gib: 20,
        min_memory_mib: 512,
    }
}

fn allocated() -> Resources {
    Resources {
        vcpus: 12,
        memory_mib: 16384,
        disk_gib: 120,
    }
}

fn requested() -> Resources {
    Resources {
        vcpus: 2,
        memory_mib: 4096,
        disk_gib: 40,
    }
}

#[test]
fn test_allocatable() {
    let result = allocatable(host(), &policy()).unwrap();
    assert_eq!(result.vcpus, 28);
    assert_eq!(result.memory_mib, 28672);
    assert_eq!(result.disk_gib, 480);
}

#[test]
fn test_sum() {
    let resources = [
        Resources { vcpus: 2, memory_mib: 4096, disk_gib: 20 },
        Resources { vcpus: 4, memory_mib: 8192, disk_gib: 40 },
    ];

    let result = sum(resources).unwrap();
    assert_eq!(result.vcpus, 6);
    assert_eq!(result.memory_mib, 12288);
    assert_eq!(result.disk_gib, 60);
}

#[test]
fn test_available() {
    let capacity = allocatable(host(), &policy()).unwrap();
    let result = available(capacity, allocated());

    assert_eq!(result.vcpus, 16);
    assert_eq!(result.memory_mib, 12288);
    assert_eq!(result.disk_gib, 360);
}

#[test]
fn test_admission_accepted() {
    assert!(check(host(), allocated(), requested(), &policy()).is_ok());
}

#[test]
fn test_insufficient_cpu() {
    let mut request = requested();
    request.vcpus = 32;
    assert!(check(host(), allocated(), request, &policy()).is_err());
}

#[test]
fn test_insufficient_memory() {
    let mut request = requested();
    request.memory_mib = 16384;
    assert!(check(host(), allocated(), request, &policy()).is_err());
}

#[test]
fn test_insufficient_storage() {
    let mut request = requested();
    request.disk_gib = 400;
    assert!(check(host(), allocated(), request, &policy()).is_err());
}

#[test]
fn test_max_instances() {
    let result = max_instances(host(), allocated(), requested(), &policy()).unwrap();
    assert_eq!(result, 3);
}

#[test]
fn test_cpu_usage() {
    let result = cpu_usage(0, 15_000_000_000, Duration::from_secs(5), 4).unwrap();
    assert_eq!(result, 75.0);
}

#[test]
fn test_memory_usage() {
    assert_eq!(memory_usage(6144, 8192).unwrap(), 75.0);
}

#[test]
fn test_invalid_policy() {
    let mut value = policy();
    value.cpu_overcommit = 0;
    assert!(allocatable(host(), &value).is_err());
}

#[test]
fn test_invalid_request() {
    assert!(check(host(), allocated(), Resources::default(), &policy()).is_err());
}

#[test]
fn test_overallocated() {
    let allocated = Resources {
        vcpus: 32,
        memory_mib: 32768,
        disk_gib: 500,
    };

    let result = info(host(), allocated, &policy()).unwrap();

    assert_eq!(result.available, Resources::default());
    assert_eq!(result.overallocated.vcpus, 4);
    assert_eq!(result.overallocated.memory_mib, 4096);
    assert_eq!(result.overallocated.disk_gib, 20);
}

#[test]
fn test_allocation_overflow() {
    let resources = [
        Resources { vcpus: u32::MAX, memory_mib: 0, disk_gib: 0 },
        Resources { vcpus: 1, memory_mib: 0, disk_gib: 0 },
    ];

    assert!(sum(resources).is_err());
}

#[test]
fn test_invalid_utilization() {
    assert!(cpu_usage(100, 50, Duration::from_secs(1), 1).is_err());
    assert!(cpu_usage(0, 100, Duration::ZERO, 1).is_err());
    assert!(cpu_usage(0, 100, Duration::from_secs(1), 0).is_err());
    assert!(memory_usage(1024, 0).is_err());
}