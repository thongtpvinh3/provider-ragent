use anyhow::{ensure, Context, Result};
use std::{fs, fs::{File, OpenOptions}, path::{Path, PathBuf}};
use uuid::Uuid;
use crate::{host, resource};
use crate::{bootstrap::Runtime, config::Config, tools::Tools};
use crate::hypervisor::{self, Hypervisor, VmState};
use crate::image::ImageService;
use crate::resource::{Resources, ResourceStatus};
use super::model::VirtualMachine;
use super::repository::VmRepository;
use crate::command::{CommandInterrupted, RecoveryRequired};

pub struct Agent {
    root: PathBuf,
    config: Config,
    tools: Tools,
    pub(super) driver: Box<dyn Hypervisor>,
    pub(super) repository: VmRepository,
    pub(super) images: ImageService,
    _lock: File,
}

impl Agent {

    /* Khởi tạo môi trường hoạt động và các dependency cần thiết cho Agent */
    pub fn open(runtime: &Runtime) -> Result<Self> {
        eprintln!("[INFO] [Compute] Detecting Hypervisor");
        let driver = hypervisor::detect_with_tools(&runtime.tools)?;
        eprintln!("[INFO] [Compute] Detected Hypervisor: {:?}", driver.kind());
        Self::open_with_driver(&runtime.data_dir, driver, runtime.config.clone(), runtime.tools.clone())
    }

    pub(super) fn open_with_driver(root: &Path, driver: Box<dyn Hypervisor>, config: Config, tools: Tools) -> Result<Self> {
        let root = std::path::absolute(root)?;
        fs::create_dir_all(&root)?;
        eprintln!("[INFO] [Compute] Acquiring Agent lock");

        let lock = OpenOptions::new().create(true).truncate(false).read(true).write(true).open(root.join("agent.lock"))?;
        fs2::FileExt::try_lock_exclusive(&lock).context("Another Agent is running")?;

        eprintln!("[INFO] [Compute] Agent lock acquired");
        eprintln!("[INFO] [Compute] Initializing VM repository");

        let repository = VmRepository::new(root.join("instances"))?;
        eprintln!("[INFO] [Compute] Initializing Image service");

        let images = ImageService::open(&root.join("images"), tools.clone())?;
        Ok(Self { root, config, tools, driver, repository, images, _lock: lock })
    }

    /* Lấy đường dẫn thư mục dữ liệu chính của Agent */
    pub fn root(&self) -> &Path {
        &self.root
    }

    /* Xác định vị trí lưu trữ các base image trên Host. */
    pub fn images_dir(&self) -> PathBuf {
        self.root.join("images")
    }

    /* Truy xuất thông tin đầy đủ của một VM dựa trên UUID */
    pub fn get(&self, id: Uuid) -> Result<VirtualMachine> {
        let record = self.repository.find(id)?;
        let state = self.driver.state(id)?;
        Ok(VirtualMachine { record, state })
    }

    /* Lấy danh sách tất cả VM được quản lý bởi Agent cùng trạng thái hoạt động thực tế */
    pub fn list(&self) -> Result<Vec<VirtualMachine>> {
        self.repository.find_all()?.into_iter().map(|record| {
            let state = self.driver.state(record.id)?;
            Ok(VirtualMachine { record, state })
        }).collect()
    }

    /* Tính tổng lượng CPU, RAM và Disk đã cam kết cấp phát cho các VM do Agent quản lý */
    pub fn reserved(&self, exclude: Option<Uuid>) -> Result<Resources> {
        resource::sum(self.repository.find_all()?.into_iter()
            .filter(|vm| Some(vm.id) != exclude)
            .map(|vm| vm.request.resources))
    }

    pub fn resource_info(&self) -> Result<ResourceStatus> {
        let config = self.config.resource()?;
        let host = host::info(&self.root.join("instances"))?;
        resource::info(config.capacity(&host)?, self.reserved(None)?, &config.policy)
    }

    pub(crate) fn check_resources(&self, requested: Resources, exclude: Option<Uuid>) -> Result<()> {
        eprintln!("[INFO] [Compute] Checking requested resources: {} vCPUs, {} MiB RAM, {} GiB Disk", requested.vcpus, requested.memory_mib, requested.disk_gib);

        let config = self.config.resource()?;
        let host = host::info(&self.root.join("instances"))?;
        resource::check(config.capacity(&host)?, self.reserved(exclude)?, requested, &config.policy)?;
        eprintln!("[INFO] [Compute] Resource validation passed");
        Ok(())
    }

    pub(crate) fn tools(&self) -> &Tools {
        &self.tools
    }

    /* Thay đổi lượng vCPU và RAM được cấp phát cho VM */
    pub fn update(&mut self, id: Uuid, vcpus: u32, memory_mib: u64) -> Result<VirtualMachine> {
        eprintln!("[INFO] [Compute] Updating VM {id}");

        let mut record = self.repository.find(id)?;
        ensure!(record.provisioning_complete, "VM provisioning incomplete");
        ensure!(self.driver.state(id)? == VmState::Stopped, "VM must be stopped");

        let previous = record.request.resources;
        let resources = Resources { vcpus, memory_mib, disk_gib: previous.disk_gib };

        eprintln!("[INFO] [Compute] CPU: {} -> {} vCPUs", previous.vcpus, resources.vcpus);
        eprintln!("[INFO] [Compute] RAM: {} -> {} MiB", previous.memory_mib, resources.memory_mib);

        self.check_resources(resources, Some(id))?;
        eprintln!("[INFO] [Compute] Resizing VM {id}");

        self.driver.resize(id, resources)?;
        record.request.resources = resources;
        eprintln!("[INFO] [Compute] Saving VM metadata");

        if let Err(error) = self.repository.save(&record) {
            eprintln!("[WARN] [Compute] Cannot save VM metadata, rolling back resize for VM {id}");

            return match self.driver.resize(id, previous) {
                Ok(()) => {
                    eprintln!("[INFO] [Compute] Resize rollback completed for VM {id}");
                    Err(error.context("Metadata save failed; resize rolled back"))
                }
                Err(rollback) => Err(error.context(format!("Resize rollback failed: {rollback:#}; inspect VM {id}"))),
            };
        }

        eprintln!("[INFO] [Compute] VM {id} configuration updated successfully");
        self.get(id)
    }

    /* Xóa VM khỏi Hypervisor và giải phóng dữ liệu cục bộ liên quan đến VM */
    pub fn delete(&mut self, id: Uuid) -> Result<()> {
        eprintln!("[INFO] [Compute] Deleting VM {id}");
        self.repository.find(id)?;
        match self.driver.state(id)? {
            VmState::Stopped => {
                eprintln!("[INFO] [Compute] Removing VM from Hypervisor");
                if let Err(error) = self.driver.delete(id) {
                    eprintln!("[ERROR] [Compute] Hypervisor deletion failed: {error:#}");
                    if error.is::<CommandInterrupted>() {
                        return Err(error.context(RecoveryRequired(format!("VM {id} deletion interrupted"))));
                    }
                    let state = self.driver.state(id)
                        .map_err(|check| check.context(RecoveryRequired(format!("Cannot verify deletion of VM {id}"))))?;
                    if state != VmState::Missing {
                        return Err(error.context(RecoveryRequired(format!("VM {id} deletion requires recovery"))));
                    }
                }
                let state = self.driver.state(id)
                    .map_err(|error| error.context(RecoveryRequired(format!("Cannot verify deletion of VM {id}"))))?;
                if state != VmState::Missing {
                    return Err(RecoveryRequired(format!("VM {id} still exists after deletion")).into());
                }
            }
            VmState::Missing => {
                eprintln!("[INFO] [Compute] VM {id} is already absent from Hypervisor");
            }
            _ => anyhow::bail!("VM must be stopped before deletion"),
        }
        eprintln!("[INFO] [Compute] Removing local VM resources");
        self.repository.delete(id)
            .map_err(|error| error.context(RecoveryRequired(format!("Cannot release local resources of VM {id}"))))?;

        eprintln!("[INFO] [Compute] VM {id} deleted successfully");
        Ok(())
    }

    pub(crate) fn driver(&self) -> &dyn Hypervisor {
        self.driver.as_ref()
    }

    pub(crate) fn repository(&self) -> &VmRepository {
        &self.repository
    }
}