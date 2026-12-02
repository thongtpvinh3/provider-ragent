use anyhow::Result;
use super::driver::Hypervisor;

pub fn detect() -> Result<Box<dyn Hypervisor>> {
    #[cfg(target_os = "linux")]
    {
        Ok(Box::new(super::kvm::Kvm))
    }

    #[cfg(target_os = "windows")]
    {
        Ok(Box::new(super::virtualbox::VirtualBox))
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        anyhow::bail!("Unsupported operating system")
    }
}