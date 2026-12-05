use anyhow::{ensure, Result};
use std::{fs, path::{Path, PathBuf}};
use super::{checksum, importer, qemu, validation, sync};
use super::model::{ImageDetails, ImageMetadata, ImageCapabilities, ImportImageRequest, SyncReport};
use super::repository::ImageRepository;
use crate::tools::Tools;

pub struct ImageService {
    repository: ImageRepository,
    tools: Tools,
}

impl ImageService {
    pub fn open(root: &Path, tools: Tools) -> Result<Self> {
        Ok(Self { repository: ImageRepository::open(root)?, tools })
    }

    pub fn import(&mut self, request: ImportImageRequest, source: &Path) -> Result<ImageMetadata> {
        importer::import(&self.tools.qemu_img()?, &self.repository, request, source)
    }

    pub fn get(&self, id: &str) -> Result<ImageMetadata> {
        self.repository.find(id)
    }

    pub fn list(&self) -> Result<Vec<ImageMetadata>> {
        self.repository.find_all()
    }

    pub fn search(&self, keyword: &str) -> Result<Vec<ImageMetadata>> {
        let keyword = keyword.trim().to_lowercase();

        Ok(self.list()?.into_iter().filter(|image| {
            image.id.contains(&keyword)
                || image.details.name.to_lowercase().contains(&keyword)
                || image.details.os.to_lowercase().contains(&keyword)
        }).collect())
    }

    pub fn resolve(&self, id: &str) -> Result<PathBuf> {
        self.get(id)?;
        self.repository.resolve(id)
    }

    pub fn update(&mut self, id: &str, details: ImageDetails) -> Result<ImageMetadata> {
        validation::validate_details(&details)?;

        let mut metadata = self.get(id)?;
        metadata.details = details;

        self.repository.save(&self.repository.directory(id)?, &metadata)?;
        Ok(metadata)
    }

    pub fn verify(&self, id: &str) -> Result<()> {
        let metadata = self.get(id)?;
        let path = self.repository.resolve(id)?;

        eprintln!("[INFO] [Image] Checking file size of {}", metadata.id);
        ensure!(fs::metadata(&path)?.len() == metadata.file_size_bytes, "Image size mismatch");
        eprintln!("[INFO] [Image] Verifying SHA-256 checksum of {}", metadata.id);

        checksum::verify_sha256(&path, &metadata.sha256)?;
        eprintln!("[INFO] [Image] Validating QCOW2 header");

        validation::validate_qcow2(&path)?;

        let program = self.tools.qemu_img()?;
        eprintln!("[INFO] [Image] Checking QCOW2 image integrity");

        qemu::check(&program, &path)?;
        eprintln!("[INFO] [Image] Verifying virtual disk size");

        ensure!(qemu::inspect(&program, &path)? == metadata.virtual_size_bytes, "Virtual size mismatch");

        Ok(())
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.repository.delete(id)
    }

    pub fn sync(&mut self, server: &str) -> Result<SyncReport> {
        let directory = self.repository.root().to_path_buf();
        sync::synchronize(self, &directory, server)
    }

    pub(crate) fn list_read_only(root: &Path) -> Result<Vec<ImageMetadata>> {
        ImageRepository::read_all(root)
    }

    pub(super) fn update_capabilities(&mut self, id: &str, capabilities: ImageCapabilities) -> Result<()> {
        eprintln!("[INFO] [Image] Updating capabilities for {id}");
        eprintln!("[INFO] [Image] Verifying local image before metadata update");
        self.verify(id)?;

        let mut metadata = self.get(id)?;
        metadata.capabilities = capabilities;
        self.repository.save(&self.repository.directory(id)?, &metadata)?;
        eprintln!("[INFO] [Image] Capabilities: {:?}", capabilities);
        eprintln!("[INFO] [Image] Image {id} capabilities updated successfully");

        Ok(())
    }
}