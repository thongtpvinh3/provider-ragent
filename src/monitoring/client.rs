use anyhow::{bail, ensure, Result};
use prost::Message;
use reqwest::{blocking::Client, redirect::Policy, StatusCode, Url};
use snap::raw::Encoder;
use std::{thread, time::Duration};
use super::model::WriteRequest;

pub(super) struct RemoteWriter {
    client: Client,
    url: Url,
    token: Option<String>,
}

pub(super) fn encode(request: &WriteRequest) -> Result<Vec<u8>> {
    Ok(Encoder::new().compress_vec(&request.encode_to_vec())?)
}

impl RemoteWriter {
    pub fn new(server: &str, token: Option<String>) -> Result<Self> {
        let url = Url::parse(server)?;
        let local = url.scheme() == "http" && url.host_str() == Some("127.0.0.1");

        ensure!(url.scheme() == "https" || local, "Prometheus requires HTTPS");
        ensure!(url.host_str().is_some(), "Invalid Prometheus URL");
        ensure!(url.username().is_empty() && url.password().is_none(), "Invalid Prometheus URL");
        ensure!(url.query().is_none() && url.fragment().is_none(), "Invalid Prometheus URL");
        ensure!(url.path().ends_with("/api/v1/write"), "Invalid Remote Write endpoint");
        ensure!(local || token.is_some(), "Missing Prometheus access token");

        if let Some(value) = &token {
            ensure!(!value.is_empty() && value.len() <= 4096 && value.bytes().all(|b| b.is_ascii_graphic()), "Invalid Prometheus access token");
        }

        let client = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .redirect(Policy::none())
            .user_agent(concat!("provider-ragent/", env!("CARGO_PKG_VERSION")))
            .build()?;

        Ok(Self { client, url, token })
    }

    pub fn send(&self, request: &WriteRequest) -> Result<()> {
        let body = encode(request)?;
        let mut delay = 1;

        loop {
            let mut request = self.client.post(self.url.clone())
                .header("Content-Type", "application/x-protobuf")
                .header("Content-Encoding", "snappy")
                .header("X-Prometheus-Remote-Write-Version", "0.1.0")
                .body(body.clone());

            if let Some(token) = &self.token {
                request = request.bearer_auth(token);
            }
            let error = match request.send() {
                Ok(response) if response.status().is_success() => {
                    if delay > 1 {
                        eprintln!("[INFO] [Monitoring/RemoteWrite] Retry succeeded: HTTP {}", response.status());
                    }
                    return Ok(());
                }
                Ok(response) if response.status().is_server_error() || response.status() == StatusCode::TOO_MANY_REQUESTS => format!("Prometheus returned HTTP {}", response.status()),
                Ok(response) => bail!("Prometheus rejected metrics: HTTP {}", response.status()),
                Err(_) => "Cannot connect to Prometheus".to_string(),
            };

            if delay > 2 {
                bail!("{error}");
            }
            eprintln!("[WARN] [Monitoring/RemoteWrite] {error}; retrying in {delay}s");

            thread::sleep(Duration::from_secs(delay));
            delay *= 2;
        }
    }
}