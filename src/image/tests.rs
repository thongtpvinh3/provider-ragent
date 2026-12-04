use super::*;
use std::fs;

#[test]
fn test_checksum() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("test.img");

    fs::write(&path, "hello world").unwrap();

    let hash = calculate_sha256(&path).unwrap();
    assert_eq!(hash, "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9");
    assert!(verify_sha256(&path, &hash).is_ok());
}

#[test]
fn test_invalid_image_id() {
    for id in ["../ubuntu", "con", "Ubuntu", "com1"] {
        assert!(super::validation::validate_id(id).is_err());
    }
}

#[test]
fn test_empty_repository() {
    let temp = tempfile::tempdir().unwrap();
    let service = ImageService::open(temp.path(), Default::default()).unwrap();

    assert!(service.list().unwrap().is_empty());
}

#[test]
#[ignore]
fn test_image_import() {
    let temp = tempfile::tempdir().unwrap();
    let source = temp.path().join("base.qcow2");

    let program = crate::tools::Tools::default().qemu_img().unwrap();
    let status = std::process::Command::new(program).args(["create", "-f", "qcow2"]).arg(&source).arg("1G").status().unwrap();
    assert!(status.success());

    let mut service = ImageService::open(&temp.path().join("images"), Default::default()).unwrap();

    let request = ImportImageRequest {
        id: "ubuntu-24".into(),
        details: ImageDetails {
            name: "Ubuntu Test".into(),
            os: "ubuntu".into(),
            architecture: "x86_64".into(),
            description: String::new(),
        },
        expected_sha256: Some(calculate_sha256(&source).unwrap()),
    };

    service.import(request, &source).unwrap();
    service.verify("ubuntu-24").unwrap();
    service.delete("ubuntu-24").unwrap();

    assert!(source.is_file());
}
