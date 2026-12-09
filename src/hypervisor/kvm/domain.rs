use anyhow::{Context, Result};
use std::path::Path;
use uuid::Uuid;
use xmltree::{Element, XMLNode};
use crate::command::path;
use crate::resource::Resources;
use crate::hypervisor::{Firmware, VmHardware};

/* Chuyển đổi ký tự đặc biệt để đảm bảo XML hợp lệ */
fn escape(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

/* Sinh Domain XML từ cấu hình VM */
pub(super) fn generate(id: Uuid, resources: Resources, disk: &Path, seed: Option<&Path>, hardware: &VmHardware) -> Result<String> {
    let disk = escape(path(disk)?);

    let os = match hardware.firmware {
        Firmware::Bios => "<os>",
        Firmware::Uefi => r#"<os firmware="efi">"#,
    };

    let (disk_device, disk_bus, nic, cdrom_device) = if hardware.compatible {
        ("sda", "sata", "e1000", "sdb")
    } else {
        ("vda", "virtio", "virtio", "sda")
    };

    let cdrom = match seed {
        Some(seed) => format!(r#"
        <disk type="file" device="cdrom">
            <driver name="qemu" type="raw"/>
            <source file="{}"/>
            <target dev="{cdrom_device}" bus="sata"/>
            <readonly/>
        </disk>"#, escape(path(seed)?)),
        None => String::new(),
    };

    let graphics = if hardware.compatible {
        r#"<graphics type="vnc" autoport="yes" listen="127.0.0.1"/>"#
    } else {
        ""
    };

    eprintln!("[INFO] [Hypervisor/KVM] Firmware: {:?}", hardware.firmware);
    eprintln!("[INFO] [Hypervisor/KVM] Disk controller: {disk_bus}");
    eprintln!("[INFO] [Hypervisor/KVM] Network adapter: {nic}");
    eprintln!("[INFO] [Hypervisor/KVM] Seed ISO: {}", if seed.is_some() { "enabled" } else { "disabled" });

    Ok(format!(r#"
<domain type="kvm">
    <name>cc-{id}</name>
    <uuid>{id}</uuid>
    <memory unit="MiB">{memory}</memory>
    <currentMemory unit="MiB">{memory}</currentMemory>
    <vcpu placement="static">{vcpus}</vcpu>
    {os}
        <type arch="x86_64" machine="q35">hvm</type>
        <boot dev="hd"/>
    </os>
    <features>
        <acpi/>
        <apic/>
    </features>
    <devices>
        <disk type="file" device="disk">
            <driver name="qemu" type="qcow2"/>
            <source file="{disk}"/>
            <target dev="{disk_device}" bus="{disk_bus}"/>
        </disk>{cdrom}
        <interface type="network">
            <source network="default"/>
            <model type="{nic}"/>
        </interface>
        <serial type="pty">
            <target port="0"/>
        </serial>
        <console type="pty">
            <target type="serial" port="0"/>
        </console>
        {graphics}
    </devices>
</domain>
"#, memory = resources.memory_mib, vcpus = resources.vcpus))
}

/* 	Chỉnh sửa CPU và RAM trong Domain XML hiện tại */
pub(super) fn resize(xml: &str, resources: Resources) -> Result<Element> {
    let mut domain = Element::parse(xml.as_bytes())?;
    let vcpu = domain.get_mut_child("vcpu").context("Missing vCPU configuration")?;

    vcpu.attributes.remove("current");
    vcpu.children = vec![XMLNode::Text(resources.vcpus.to_string())];

    for name in ["memory", "currentMemory"] {
        let element = domain.get_mut_child(name).context("Missing memory configuration")?;
        element.attributes.insert("unit".to_string(), "MiB".to_string());
        element.children = vec![XMLNode::Text(resources.memory_mib.to_string())];
    }

    Ok(domain)
}