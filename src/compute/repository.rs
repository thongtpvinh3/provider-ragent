use anyhow::{ensure, Context, Result};
use std::{fs, io::Write, path::{Path, PathBuf}};
use uuid::Uuid;
use super::model::VmRecord;
use crate::command::RecoveryRequired;

pub(crate) struct VmRepository {
    root: PathBuf,
}

impl VmRepository {
    pub fn new(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    /* 	Xác định thư mục của VM */
    pub fn directory(&self, id: Uuid) -> PathBuf {
        self.root.join(id.to_string())
    }

    /* Tạo thư mục và metadata ban đầu */
    pub fn create(&self, record: &VmRecord) -> Result<PathBuf> {
        let dir = self.directory(record.id);
        fs::create_dir(&dir)?;
        if let Err(error) = self.save(record) {
            eprintln!("[ERROR] [Repository] Cannot save VM {}: {error:#}", record.id);
            if let Err(cleanup) = fs::remove_dir_all(&dir) {
                eprintln!("[ERROR] [Repository] Cannot clean VM {}: {cleanup}", record.id);
                return Err(error.context(RecoveryRequired(format!("VM {} directory cleanup failed: {cleanup}", record.id))));
            }
            return Err(error);
        }
        Ok(dir)
    }

    /* 	Lưu hoặc cập nhật metadata */
    pub fn save(&self, record: &VmRecord) -> Result<()> {
        let dir = self.directory(record.id);
        let mut file = tempfile::NamedTempFile::new_in(&dir)?;
        file.write_all(&serde_json::to_vec_pretty(record)?)?;
        file.as_file().sync_all()?;
        file.persist(dir.join("record.json"))?;
        Ok(())
    }

    /* 	Tìm VM theo UUID */
    pub fn find(&self, id: Uuid) -> Result<VmRecord> {
        let data = fs::read(self.directory(id).join("record.json")).context("VM metadata not found")?;
        let record: VmRecord = serde_json::from_slice(&data)?;
        ensure!(record.id == id, "Invalid VM metadata");
        Ok(record)
    }

    pub fn ids(&self) -> Result<Vec<Uuid>> {
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                if let Ok(id) = Uuid::parse_str(&entry.file_name().to_string_lossy()) {
                    if entry.file_name().to_string_lossy() == id.to_string() {
                        ids.push(id);
                    }
                }
            }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    /* 	Lấy toàn bộ VM */
    pub fn find_all(&self) -> Result<Vec<VmRecord>> {
        self.ids()?.into_iter().map(|id| self.find(id)).collect()
    }

    /* Xóa dữ liệu cục bộ của VM */
    pub fn delete(&self, id: Uuid) -> Result<()> {
        let dir = self.directory(id);

        match fs::symlink_metadata(&dir) {
            Ok(metadata) => ensure!(metadata.is_dir(), "Invalid VM directory"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }

        let record = self.find(id)?;
        let metadata = dir.join("record.json");

        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if path == metadata {
                continue;
            }
            eprintln!("[INFO] [Repository] Removing {}", path.display());
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(&path)?;
            } else {
                fs::remove_file(&path)?;
            }
        }
        fs::remove_file(&metadata)?;
        if let Err(error) = fs::remove_dir(&dir) {
            if let Err(restore) = self.save(&record) {
                return Err(anyhow::Error::new(error).context(RecoveryRequired(format!("Cannot restore VM {id} metadata: {restore:#}"))));
            }
            return Err(error.into());
        }
        eprintln!("[INFO] [Repository] VM {id} data released");
        Ok(())
    }

    pub fn read_all(root: &Path) -> Result<Vec<VmRecord>> {
        Self { root: root.to_path_buf() }.find_all()
    }
}
