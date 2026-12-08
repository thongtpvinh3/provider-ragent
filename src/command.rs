use anyhow::{ensure, Context, Result};
use std::{fmt, fs::File, io::{self, Read, Seek, SeekFrom}, path::Path, process::{Child, Command, Stdio}, thread, time::{Duration, Instant}};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
pub const EXTENDED_TIMEOUT: Duration = Duration::from_secs(300);
pub const DISK_TIMEOUT: Duration = Duration::from_secs(7200);
pub const ISO_TIMEOUT: Duration = Duration::from_secs(60);

const POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub struct CommandInterrupted {
    message: String,
    terminated: bool,
}

impl CommandInterrupted {
    pub fn terminated(&self) -> bool {
        self.terminated
    }
}

impl fmt::Display for CommandInterrupted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CommandInterrupted {}

#[derive(Debug)]
pub struct RecoveryRequired(pub String);

impl fmt::Display for RecoveryRequired {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RecoveryRequired {}

/* Thực thi command với timeout mặc định */
#[cfg(target_os = "linux")]
pub fn run(program: &str, args: &[&str]) -> Result<String> {
    run_with_timeout(program, args, DEFAULT_TIMEOUT)
}

/* Thực thi command với timeout tùy chọn */
pub fn run_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Result<String> {
    execute(Command::new(program).args(args), timeout)
}

/* Khởi tạo và quản lý tiến trình con */
pub fn execute(command: &mut Command, timeout: Duration) -> Result<String> {
    ensure!(!timeout.is_zero(), "Invalid command timeout");

    let program = command.get_program().to_string_lossy().into_owned();
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;

    let mut child = command.env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout.try_clone()?))
        .stderr(Stdio::from(stderr.try_clone()?))
        .spawn()
        .with_context(|| format!("Cannot execute {program}"))?;

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => (),
            Err(error) => return Err(interrupted(&mut child, format!("Cannot wait for {program}: {error}"))),
        }
        let remaining = timeout.saturating_sub(started.elapsed());
        if remaining.is_zero() {
            return Err(interrupted(&mut child, format!("{program} timed out after {} ms", timeout.as_millis())));
        }
        thread::sleep(POLL_INTERVAL.min(remaining));
    };

    ensure!(status.success(), "{program} exited with {status}: {}", read_output(stderr)?);
    read_output(stdout)
}

/* Xử lý command bị gián đoạn */
fn interrupted(child: &mut Child, message: String) -> anyhow::Error {
    let (message, terminated) = match terminate(child) {
        Ok(()) => (message, true),
        Err(error) => (format!("{message}; cannot confirm process termination: {error}"), false),
    };
    CommandInterrupted { message, terminated }.into()
}

/* Dừng và thu hồi tiến trình con */
fn terminate(child: &mut Child) -> io::Result<()> {
    if let Err(error) = child.kill() {
        if child.try_wait()?.is_some() {
            return Ok(());
        }
        return Err(error);
    }
    child.wait()?;
    Ok(())
}

/* Đọc kết quả thực thi */
fn read_output(mut file: File) -> Result<String> {
    file.seek(SeekFrom::Start(0))?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    Ok(String::from_utf8_lossy(&data).trim().to_string())
}

/* Lựa chọn timeout cho QEMU */
pub fn qemu_timeout(args: &[&str]) -> Duration {
    match args.first().copied() {
        Some("convert" | "check") => DISK_TIMEOUT,
        Some("measure" | "resize" | "create") => EXTENDED_TIMEOUT,
        _ => DEFAULT_TIMEOUT,
    }
}

pub fn path(value: &Path) -> Result<&str> {
    value.to_str().context("Invalid path")
}

pub fn validate_name(name: &str) -> Result<()> {
    ensure!(!name.is_empty() && name.len() <= 63, "Invalid name length");
    ensure!(!name.starts_with('-') && !name.ends_with('-'), "Invalid name");
    ensure!(name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'), "Invalid name");
    Ok(())
}
