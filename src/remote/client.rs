use anyhow::{ensure, Context, Result};
use reqwest::{blocking::Client, redirect::Policy, StatusCode, Url};
use std::{io::Read, time::{Duration, Instant}};
use super::model::{Identity, RegistrationRequest, RegistrationResponse, HeartbeatRequest};

pub(super) fn endpoint(server: &str, action: &str) -> Result<Url> {
    let mut url = Url::parse(server)?;
    let local = url.scheme() == "http" && url.host_str() == Some("127.0.0.1");

    ensure!(url.scheme() == "https" || local, "Control Plane requires HTTPS");
    ensure!(url.host_str().is_some(), "Invalid Control Plane URL");
    ensure!(url.username().is_empty() && url.password().is_none(), "Invalid Control Plane URL");
    ensure!(url.query().is_none() && url.fragment().is_none(), "Invalid Control Plane URL");

    url.path_segments_mut()
        .map_err(|_| anyhow::anyhow!("Invalid Control Plane URL"))?
        .pop_if_empty()
        .extend(["api", "v1", "agent", action]);

    Ok(url)
}

pub(super) fn create_client(timeout: u64) -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(timeout))
        .redirect(Policy::none())
        .no_proxy()
        .build()?)
}

pub(super) fn register(server: &str, token: &str, request: &RegistrationRequest) -> Result<RegistrationResponse> {
    ensure!(!token.is_empty() && token.len() <= 4096 && token.bytes().all(|b| b.is_ascii_graphic()), "Invalid enrollment token");

    let url = endpoint(server, "register")?;
    let client = create_client(30)?;

    eprintln!("[INFO] [Remote/HTTP] POST {url}");
    eprintln!("[INFO] [Remote/HTTP] Registration timeout: 30s");

    let started = Instant::now();
    let response = client.post(url)
        .bearer_auth(token)
        .header("Content-Type", "application/json")
        .body(serde_json::to_vec(request)?)
        .send()
        .context("Cannot register with Control Plane")?;

    eprintln!("[INFO] [Remote/HTTP] Received HTTP {} in {} ms", response.status(), started.elapsed().as_millis());
    ensure!(response.status() == StatusCode::CREATED, "Registration failed: HTTP {}", response.status());

    let mut data = Vec::new();
    response.take(16385).read_to_end(&mut data)?;

    ensure!(data.len() <= 16384, "Registration response is too large");
    eprintln!("[INFO] [Remote/HTTP] Validating registration response");

    let result: RegistrationResponse = serde_json::from_slice(&data)
        .map_err(|_| anyhow::anyhow!("Invalid registration response"))?;

    ensure!(!result.provider_id.is_nil(), "Invalid Provider ID");
    ensure!(result.access_token.len() >= 32 && result.access_token.len() <= 4096 && result.access_token.bytes().all(|b| b.is_ascii_graphic()), "Invalid access token");
    eprintln!("[INFO] [Remote/HTTP] Registration response validated");

    Ok(result)
}

pub(super) fn heartbeat(client: &Client, url: &Url, identity: &Identity) -> Result<StatusCode> {
    let request = HeartbeatRequest::idle(identity.provider_id);

    let response = client.post(url.clone())
        .bearer_auth(&identity.access_token)
        .header("Content-Type", "application/json")
        .body(serde_json::to_vec(&request)?)
        .send()
        .map_err(|_| anyhow::anyhow!("Cannot send heartbeat to Control Plane"))?;

    Ok(response.status())
}