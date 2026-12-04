use anyhow::Result;
use std::path::Path;
use crate::{resource, image::ImageService};
use crate::hypervisor::Hypervisor;
use crate::resource::{HostCapacity, ResourcePolicy, ResourceStatus};
use super::model::VirtualMachine;
use super::repository::VmRepository;

pub(crate) struct Inventory {
    pub resources: ResourceStatus,
    pub instances: Vec<VirtualMachine>,
    pub image_count: usize,
}

impl Inventory {
    pub fn read(root: &Path, driver: &dyn Hypervisor, capacity: HostCapacity, policy: &ResourcePolicy) -> Result<Self> {
        let records = VmRepository::read_all(&root.join("instances"))?;
        let allocated = resource::sum(records.iter().map(|record| record.request.resources))?;
        let resources = resource::info(capacity, allocated, policy)?;

        let instances = records.into_iter().map(|record| {
            let state = driver.state(record.id)?;
            Ok(VirtualMachine { record, state })
        }).collect::<Result<Vec<_>>>()?;

        let image_count = ImageService::list_read_only(&root.join("images"))?.len();

        Ok(Self { resources, instances, image_count })
    }
}