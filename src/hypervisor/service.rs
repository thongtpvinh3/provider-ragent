use anyhow::Result;
use crate::tools::Tools;
use super::driver::Hypervisor;


pub fn detect() -> Result<Box<dyn Hypervisor>> {
    detect_with_tools(&Tools::default())
}

pub fn detect_with_tools(_tools: &Tools) -> Result<Box<dyn Hypervisor>> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(super::kvm::Kvm))
    }

    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(super::virtualbox::VirtualBox::new(_tools.clone())))
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        anyhow::bail!("Unsupported operating system")
    }
}