use anyhow::Result;
use crate::command::run;

const CONNECTION_URI: &str = "qemu:///system";

pub(super) fn execute(args: &[&str]) -> Result<String> {
    let mut command = vec!["-c", CONNECTION_URI];
    command.extend_from_slice(args);
    run("virsh", &command)
}