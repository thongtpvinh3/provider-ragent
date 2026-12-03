use prost::Message;
use snap::raw::Decoder;
use uuid::Uuid;
use super::{client, model::{Batch, WriteRequest}};

#[test]
fn test_metric() {
    let id = Uuid::new_v4();
    let mut batch = Batch::new(id, 1000);

    batch.add("cockpit_host_cpu_usage_ratio", 0.5);

    let request = batch.finish();
    let series = &request.timeseries[0];

    assert_eq!(series.samples[0].value, 0.5);
    assert_eq!(series.samples[0].timestamp, 1000);
    assert_eq!(series.labels[0].name, "__name__");
    assert!(series.labels.iter().any(|label| label.name == "provider_id" && label.value == id.to_string()));
    assert!(series.labels.windows(2).all(|pair| pair[0].name < pair[1].name));
}

#[test]
fn test_metric_labels() {
    let mut batch = Batch::new(Uuid::new_v4(), 1000);
    batch.add_with_labels("cockpit_provider_vcpus", 8.0, &[("state", "available")]);
    let request = batch.finish();
    assert!(request.timeseries[0].labels.iter().any(|label| label.name == "state" && label.value == "available"));
}

#[test]
fn test_remote_write_encoding() {
    let mut batch = Batch::new(Uuid::new_v4(), 1000);

    batch.add("cockpit_agent_up", 1.0);

    let request = batch.finish();
    let encoded = client::encode(&request).unwrap();
    let decoded = Decoder::new().decompress_vec(&encoded).unwrap();
    let result = WriteRequest::decode(decoded.as_slice()).unwrap();

    assert_eq!(request, result);
}