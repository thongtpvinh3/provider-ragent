use super::*;

#[test]
fn test_gib_to_bytes() {
    assert_eq!(gib_to_bytes(1).unwrap(), 1073741824);
    assert_eq!(gib_to_bytes(20).unwrap(), 21474836480);
}

#[test]
fn test_disk_format() {
    assert_eq!(DiskFormat::Qcow2.as_str(), "qcow2");
    assert_eq!(DiskFormat::Vdi.as_str(), "vdi");
    assert_eq!(DiskFormat::Qcow2.file_name(), "disk.qcow2");
    assert_eq!(DiskFormat::Vdi.file_name(), "disk.vdi");
}

#[test]
fn test_required_space() {
    let qcow2 = required_space(20, DiskFormat::Qcow2).unwrap();
    let vdi = required_space(20, DiskFormat::Vdi).unwrap();

    assert_eq!(qcow2, 21_541_945_344);
    assert_eq!(vdi, qcow2 * 2);
}

#[test]
fn test_sufficient_space() {
    let available = gib_to_bytes(100).unwrap();
    assert!(check_space(available, 20, DiskFormat::Qcow2).is_ok());
    assert!(check_space(available, 20, DiskFormat::Vdi).is_ok());
}

#[test]
fn test_insufficient_space() {
    let available = gib_to_bytes(30).unwrap();
    assert!(check_space(available, 20, DiskFormat::Qcow2).is_ok());
    assert!(check_space(available, 20, DiskFormat::Vdi).is_err());
}

#[test]
fn test_utilization() {
    assert_eq!(utilization(8, 50).unwrap(), 16.0);
}

#[test]
fn test_invalid_disk_size() {
    assert!(required_space(0, DiskFormat::Qcow2).is_err());
    assert!(gib_to_bytes(u64::MAX).is_err());
    assert!(utilization(10, 0).is_err());
}

#[test]
#[ignore]
fn test_disk_provisioning() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("base.qcow2");
    let program = crate::tools::Tools::default().qemu_img().unwrap();

    super::qemu::execute(&program, &["create", "-f", "qcow2", source.to_str().unwrap(), "1G"]).unwrap();

    for format in [DiskFormat::Qcow2, DiskFormat::Vdi] {
        let target = prepare(&program, &source, temp.path(), 2, format).unwrap();
        let info = inspect(&program, &target, format).unwrap();

        assert_eq!(info.virtual_size_bytes, gib_to_bytes(2).unwrap());
        assert_eq!(info.format, format);
        assert!(target.is_file());
    }

    assert_eq!(virtual_size(&program, &source).unwrap(), gib_to_bytes(1).unwrap());
}