use anyhow::{ensure, Result};
use std::path::Path;
use crate::image::{ImageDetails, ImageMetadata, ImportImageRequest};
use super::service::Agent;
use std::path::PathBuf;

impl Agent {
    pub fn import_image(&mut self, request: ImportImageRequest, source: &Path) -> Result<ImageMetadata> {
        self.images.import(request, source)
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
        self.images.verify(id)
    }

    pub fn update_image(&mut self, id: &str, details: ImageDetails) -> Result<ImageMetadata> {
        self.images.update(id, details)
    }

    pub fn delete_image(&mut self, id: &str) -> Result<()> {
        ensure!(!self.repository.find_all()?.iter().any(|vm| vm.request.image == id), "Image is referenced by a VM");
        self.images.delete(id)
    }

    pub(crate) fn resolve_image(&self, id: &str) -> Result<PathBuf> {
        self.images.resolve(id)
    }
}