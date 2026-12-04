use anyhow::{ensure, Result};
use std::{path::PathBuf, time::Instant};
use crate::image::{ImageDetails, ImageMetadata, SyncReport};
use super::service::Agent;

impl Agent {
    
    pub fn sync_images(&mut self, server: &str) -> Result<SyncReport> {
        let started = Instant::now();
        eprintln!("[INFO] [Compute] Synchronizing images");

        let report = self.images.sync(server)?;
        eprintln!("[INFO] [Compute] Image synchronization: {} imported, {} skipped, {} errors", report.imported.len(), report.skipped.len(), report.errors.len());

        if !report.errors.is_empty() {
            eprintln!("[WARN] [Compute] Image synchronization completed with errors");
        }
        eprintln!("[INFO] [Compute] Image synchronization finished in {} ms", started.elapsed().as_millis());
        Ok(report)
    }

    pub fn get_image(&self, id: &str) -> Result<ImageMetadata> {
        self.images.get(id)
    }

    pub fn list_images(&self) -> Result<Vec<ImageMetadata>> {
        self.images.list()
    }

    pub fn search_images(&self, keyword: &str) -> Result<Vec<ImageMetadata>> {
        self.images.search(keyword)
    }

    pub fn verify_image(&self, id: &str) -> Result<()> {
        eprintln!("[INFO] [Compute] Verifying image {id}");
        self.images.verify(id)?;

        eprintln!("[INFO] [Compute] Image {id} verified successfully");
        Ok(())
    }

    pub fn update_image(&mut self, id: &str, details: ImageDetails) -> Result<ImageMetadata> {
        eprintln!("[INFO] [Compute] Updating image metadata: {id}");
        let metadata = self.images.update(id, details)?;

        eprintln!("[INFO] [Compute] Image {id} metadata updated successfully");
        Ok(metadata)
    }

    pub fn delete_image(&mut self, id: &str) -> Result<()> {
        eprintln!("[INFO] [Compute] Deleting image {id}");
        ensure!(!self.repository.find_all()?.iter().any(|vm| vm.request.image == id), "Image is referenced by a VM");

        self.images.delete(id)?;
        eprintln!("[INFO] [Compute] Image {id} deleted successfully");

        Ok(())
    }

    pub(crate) fn resolve_image(&self, id: &str) -> Result<PathBuf> {
        self.images.resolve(id)
    }
}