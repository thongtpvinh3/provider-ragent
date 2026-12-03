use prost::Message;
use uuid::Uuid;

#[derive(Clone, PartialEq, Message)]
pub(super) struct Label {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

#[derive(Clone, PartialEq, Message)]
pub(super) struct Sample {
    #[prost(double, tag = "1")]
    pub value: f64,
    #[prost(int64, tag = "2")]
    pub timestamp: i64,
}

#[derive(Clone, PartialEq, Message)]
pub(super) struct TimeSeries {
    #[prost(message, repeated, tag = "1")]
    pub labels: Vec<Label>,
    #[prost(message, repeated, tag = "2")]
    pub samples: Vec<Sample>,
}

#[derive(Clone, PartialEq, Message)]
pub(super) struct WriteRequest {
    #[prost(message, repeated, tag = "1")]
    pub timeseries: Vec<TimeSeries>,
}

pub(super) struct Batch {
    provider_id: String,
    timestamp: i64,
    request: WriteRequest,
}

impl Batch {
    pub fn new(provider_id: Uuid, timestamp: i64) -> Self {
        Self {
            provider_id: provider_id.to_string(),
            timestamp,
            request: WriteRequest { timeseries: Vec::new() },
        }
    }

    pub fn add(&mut self, name: &str, value: f64) {
        self.add_with_labels(name, value, &[]);
    }

    pub fn add_with_labels(&mut self, name: &str, value: f64, extra: &[(&str, &str)]) {
        let mut labels = vec![
            Label { name: "__name__".into(), value: name.into() },
            Label { name: "provider_id".into(), value: self.provider_id.clone() },
            Label { name: "node_type".into(), value: "host".into() },
            Label { name: "job".into(), value: "provider-ragent".into() },
        ];

        labels.extend(extra.iter().map(|(name, value)| Label {
            name: (*name).into(),
            value: (*value).into(),
        }));

        labels.sort_by(|a, b| a.name.cmp(&b.name));

        self.request.timeseries.push(TimeSeries {
            labels,
            samples: vec![Sample { value, timestamp: self.timestamp }],
        });
    }

    pub fn finish(self) -> WriteRequest {
        self.request
    }
}