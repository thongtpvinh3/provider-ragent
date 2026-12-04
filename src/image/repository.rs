use anyhow::{ensure, Context, Result};
use std::{fs, fs::{File, OpenOptions}, io::Write, path::{Path, PathBuf}};
use super::model::ImageMetadata;
use super::validation::validate_id;

pub(super) struct ImageRepository {
    root: PathBuf,
    _lock: File,
}

impl ImageRepository {

    /* Khởi tạo và khóa Repository (Có Exclusive Lock) */
    pub fn open(root: &Path) -> Result<Self> {
        let root = std::path::absolute(root)?;
        fs::create_dir_all(&root)?;

        let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(root.join("repository.lock"))?;
        fs2::FileExt::try_lock_exclusive(&lock).context("Image repository is locked")?;

        Ok(Self { root, _lock: lock })
    }

    /* Lấy đường dẫn Repository */
    pub fn root(&self) -> &Path {
        &self.root
    }

    /* Xác định thư mục Image */
    pub fn directory(&self, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        Ok(self.root.join(id))
    }

    /* Kiểm tra Image đã tồn tại chưa */
    pub fn exists(&self, id: &str) -> Result<bool> {
        Ok(self.directory(id)?.try_exists()?)
    }

    /* Lấy đường dẫn file QCOW2 */
    pub fn resolve(&self, id: &str) -> Result<PathBuf> {
        Self::resolve_at(&self.root, id)
    }

    fn resolve_at(root: &Path, id: &str) -> Result<PathBuf> {
        validate_id(id)?;
        let dir = root.join(id);
        ensure!(fs::symlink_metadata(&dir)?.is_dir(), "Invalid image directory");
        let path = dir.join("image.qcow2");
        ensure!(fs::symlink_metadata(&path)?.is_file(), "Image file not found");
        Ok(path)
    }

    /* 	Ghi metadata */
    pub fn save(&self, dir: &Path, metadata: &ImageMetadata) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(&serde_json::to_vec_pretty(metadata)?)?;
        file.as_file().sync_all()?;
        file.persist(dir.join("metadata.json"))?;
        Ok(())
    }

    /* Tìm Image theo ID */
    pub fn find(&self, id: &str) -> Result<ImageMetadata> {
        Self::find_at(&self.root, id)
    }

    fn find_at(root: &Path, id: &str) -> Result<ImageMetadata> {
        Self::resolve_at(root, id)?;

        let path = root.join(id).join("metadata.json");
        ensure!(fs::symlink_metadata(&path)?.is_file(), "Invalid metadata file");

        let metadata: ImageMetadata = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(metadata.id == id, "Invalid image metadata");

        Ok(metadata)
    }

    /* Liệt kê tất cả Image (Không cần lock) */
    pub fn find_all(&self) -> Result<Vec<ImageMetadata>> {
        Self::read_all(&self.root)
    }

    pub fn read_all(root: &Path) -> Result<Vec<ImageMetadata>> {
        let mut images = Vec::new();

        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            if validate_id(&id).is_ok() {
                images.push(Self::find_at(root, &id)?);
            }
        }
        images.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(images)
    }

    /* Đưa Image đã import vào Repository */
    pub fn publish(&self, source: &Path, id: &str) -> Result<()> {
        ensure!(!self.exists(id)?, "Image already exists");
        fs::rename(source, self.directory(id)?)?;
        Ok(())
    }

    /* Xóa Image khỏi Repository */
    pub fn delete(&self, id: &str) -> Result<()> {
        self.find(id)?;
        fs::remove_dir_all(self.directory(id)?)?;
        Ok(())
    }
}