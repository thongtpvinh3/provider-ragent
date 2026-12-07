mod install;
mod task;

use anyhow::{bail, ensure, Result};
use std::{env, ffi::OsStr, io, os::windows::ffi::OsStrExt, process::ExitCode, ptr};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn main() -> ExitCode {
    match execute() {
        Ok(true) => {
            pause();
            ExitCode::SUCCESS
        }
        Ok(false) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("[ERROR] [Installer] {error:#}");
            pause();
            ExitCode::FAILURE
        }
    }
}

fn execute() -> Result<bool> {
    println!("CLOUD COCKPIT - Provider Agent Installer\n");

    eprintln!("[INFO] [Installer] Checking operating system");
    ensure!(cfg!(all(windows, target_arch = "x86_64")), "Windows x64 is required");

    let arguments: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let admin = unsafe { IsUserAnAdmin() != 0 };

    match args.as_slice() {
        [] => {
            let sid = task::current_sid()?;
            eprintln!("[INFO] [Installer] Current user SID: {sid}");

            if !admin {
                eprintln!("[INFO] [Installer] Requesting Administrator privileges");
                elevate(&sid)?;
                return Ok(false);
            }

            install::run(&sid)?;
        }
        ["install", sid] => {
            ensure!(admin, "Administrator privileges are required");
            task::validate_sid(sid)?;
            install::run(sid)?;
        }
        _ => bail!("Invalid installer arguments"),
    }

    Ok(true)
}

fn elevate(sid: &str) -> Result<()> {
    let executable = wide(env::current_exe()?.as_os_str());
    let operation = wide(OsStr::new("runas"));
    let arguments = wide(OsStr::new(&format!("install {sid}")));

    let result = unsafe {
        ShellExecuteW(ptr::null_mut(), operation.as_ptr(), executable.as_ptr(), arguments.as_ptr(), ptr::null(), SW_SHOWNORMAL)
    };

    ensure!(result as isize > 32, "Administrator elevation failed or was cancelled");
    Ok(())
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

fn pause() {
    println!("\nPress Enter to exit...");
    let _ = io::stdin().read_line(&mut String::new());
}