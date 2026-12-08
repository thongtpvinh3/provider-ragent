/***
   Entry point, kiểm tra platform và privileges:
   - Kiểm tra hệ điều hành và kiến trúc.
   - Kiểm tra quyền root.
   - Khởi tạo Installer
   - Xử lý kết quả và exit code
*/
mod install;
mod service;

use anyhow::{ensure, Result};
use std::{env, process::ExitCode, time::Instant};

fn main() -> ExitCode {
    let started = Instant::now();
    match execute() {
        Ok(()) => {
            eprintln!("[INFO] [Installer] Installation completed in {} ms", started.elapsed().as_millis());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("[ERROR] [Installer] {error:#}");
            eprintln!("[ERROR] [Installer] Installation failed after {} ms", started.elapsed().as_millis());
            ExitCode::FAILURE
        }
    }
}

fn execute() -> Result<()> {
    println!("CLOUD COCKPIT - Provider Agent Installer\n");

    eprintln!("[INFO] [Installer] Checking operating system");
    ensure!(cfg!(all(target_os = "linux", target_arch = "x86_64")), "Linux x86_64 is required");

    eprintln!("[INFO] [Installer] Checking privileges");
    ensure!(unsafe { libc::geteuid() } == 0, "Root privileges are required. Run installer with sudo");

    ensure!(env::args_os().len() == 1, "Invalid installer arguments");

    unsafe {
        libc::umask(0o077);
        env::set_var("PATH", "/usr/sbin:/usr/bin:/sbin:/bin");
    }

    eprintln!("[INFO] [Installer] Root privileges verified");

    install::run()
}
