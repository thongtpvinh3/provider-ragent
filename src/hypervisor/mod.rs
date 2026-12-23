mod model;
mod driver;
mod service;

#[cfg(target_os = "linux")]
mod kvm;

#[cfg(target_os = "windows")]
mod virtualbox;

pub use model::{HypervisorType, VmState, Firmware, VmHardware};
pub use driver::Hypervisor;
pub use service::{detect, detect_with_tools};