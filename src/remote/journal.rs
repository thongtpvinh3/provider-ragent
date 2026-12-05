/***
    File này có nhiệm vụ ghi nhật kí theo kiểu WAL của các command thực hiện
 */
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, fs::{self, File, OpenOptions}, io::{BufRead, BufReader, ErrorKind, Write}, path::Path, time::{SystemTime, UNIX_EPOCH}};
use uuid::Uuid;
use super::model::{RemoteCommand, CommandResult, CommandStatus};

/* Định nghĩa bốn trạng thái của command */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum JournalState {
    Received, // Đã nhận
    Executing, // Đang xử lý
    Completed, // Hoàn thành
    Reported, // đã report với Cockpit
}

/* Cấu trúc một dòng JSONL */
#[derive(Serialize, Deserialize)]
struct Record {
    timestamp_ms: u64,
    provider_id: Uuid,
    command_id: Uuid,
    state: JournalState,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

/* Kiểm tra lịch sử và thứ tự chuyển trạng thái */
#[derive(Default)]
struct History {
    seen: HashSet<Uuid>,
    active: Option<(Uuid, JournalState)>,
    unknown: bool,
}

impl History {
    fn apply(&mut self, record: &Record, provider_id: Uuid) -> Result<()> {
        let id = record.command_id;

        ensure!(!id.is_nil(), "Invalid Command ID");
        ensure!(record.provider_id == provider_id, "Journal Provider ID mismatch");

        match record.state {
            JournalState::Received => {
                ensure!(self.active.is_none() && !self.unknown, "Unresolved command in journal");
                ensure!(!self.seen.contains(&id), "Duplicate command {id}");

                let command: RemoteCommand = serde_json::from_value(record.data.clone().context("Missing command data")?)
                    .map_err(|_| anyhow::anyhow!("Invalid journal command"))?;

                ensure!(command.command_id == id && command.provider_id == provider_id, "Invalid journal command identity");
                ensure!(command.payload.is_object(), "Invalid command payload");

                self.seen.insert(id);
                self.active = Some((id, JournalState::Received));
            }
            JournalState::Executing => {
                ensure!(self.active == Some((id, JournalState::Received)), "Invalid EXECUTING transition");
                ensure!(record.data.is_none(), "Unexpected journal data");
                self.active = Some((id, JournalState::Executing));
            }
            JournalState::Completed => {
                ensure!(self.active == Some((id, JournalState::Executing)), "Invalid COMPLETED transition");
                let result: CommandResult = serde_json::from_value(record.data.clone().context("Missing command result")?)
                    .map_err(|_| anyhow::anyhow!("Invalid journal result"))?;
                result.validate()?;
                self.unknown = result.status == CommandStatus::Unknown;
                self.active = Some((id, JournalState::Completed));
            }
            JournalState::Reported => {
                ensure!(self.active == Some((id, JournalState::Completed)), "Invalid REPORTED transition");
                ensure!(record.data.is_none(), "Unexpected journal data");
                self.active = None;
            }
        }
        Ok(())
    }
}

pub(super) struct Journal {
    file: File,
    provider_id: Uuid,
    history: History,
}

impl Journal {

    /* Mở file và đọc lại lịch sử */
    pub fn open(root: &Path, provider_id: Uuid) -> Result<Self> {
        ensure!(!provider_id.is_nil(), "Invalid Provider ID");

        let directory = root.join("registration");
        let path = directory.join("commands.jsonl");

        eprintln!("[INFO] [Remote/Journal] Opening command journal: {}", path.display());

        match fs::symlink_metadata(&path) {
            Ok(metadata) => ensure!(metadata.is_file(), "Invalid command journal file"),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }

        let mut options = OpenOptions::new();
        options.create(true).read(true).append(true);

        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }

        let file = options.open(&path)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            file.sync_all()?;
            File::open(&directory)?.sync_all()?;
        }

        let mut history = History::default();
        let mut reader = BufReader::new(&file);
        let mut line = Vec::new();
        let mut count = 0usize;

        loop {
            line.clear();

            if reader.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            count += 1;
            ensure!(line.ends_with(b"\n"), "Incomplete journal record at line {count}");
            let record: Record = serde_json::from_slice(&line)
                .map_err(|_| anyhow::anyhow!("Invalid journal record at line {count}"))?;
            history.apply(&record, provider_id).with_context(|| format!("Invalid journal history at line {count}"))?;
        }
        drop(reader);
        eprintln!("[INFO] [Remote/Journal] Loaded {count} records for {} commands", history.seen.len());
        Ok(Self { file, provider_id, history })
    }

    /* Ngăn Polling khi còn Command chưa hoàn tất */
    pub fn ensure_ready(&self) -> Result<()> {
        if let Some((id, state)) = self.history.active {
            anyhow::bail!("Unfinished command {id} in state {state:?}; recovery required");
        }
        ensure!(!self.history.unknown, "Previous command requires reconciliation");
        Ok(())
    }

    pub fn received(&mut self, command: &RemoteCommand) -> Result<()> {
        self.append(command.command_id, JournalState::Received, Some(serde_json::to_value(command)?))
    }

    pub fn executing(&mut self, id: Uuid) -> Result<()> {
        self.append(id, JournalState::Executing, None)
    }

    pub fn completed(&mut self, id: Uuid, result: &CommandResult) -> Result<()> {
        result.validate()?;
        self.append(id, JournalState::Completed, Some(serde_json::to_value(result)?))
    }

    pub fn reported(&mut self, id: Uuid) -> Result<()> {
        self.append(id, JournalState::Reported, None)
    }

    /* Ghi nối tiếp và đồng bộ xuống ổ đĩa */
    fn append(&mut self, id: Uuid, state: JournalState, data: Option<Value>) -> Result<()> {
        let timestamp_ms = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
        let record = Record {
            timestamp_ms,
            provider_id: self.provider_id,
            command_id: id,
            state,
            data,
        };
        let mut bytes = serde_json::to_vec(&record)?;
        bytes.push(b'\n');
        self.history.apply(&record, self.provider_id)?;
        self.file.write_all(&bytes).context("Cannot append command journal")?;
        self.file.sync_all().context("Cannot synchronize command journal")?;
        eprintln!("[INFO] [Remote/Journal] Command {id} persisted: {state:?}");
        Ok(())
    }
}