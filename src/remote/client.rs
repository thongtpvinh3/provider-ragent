use anyhow::{ensure, Context, Result};
use reqwest::{blocking::{Client, Response}, redirect::Policy, StatusCode, Url};
use serde::{de::DeserializeOwned, Serialize};
use std::{io::Read, sync::Mutex, time::{Duration, Instant}};
use uuid::Uuid;
use super::error::{HttpError, TransportError};
use super::model::*;

pub const REGISTER_TIMEOUT: u64 = 30;
pub const REQUEST_TIMEOUT: u64 = 15;

const CONNECT_TIMEOUT: u64 = 5;
const SMALL_RESPONSE_LIMIT: usize = 16 * 1024;
const COMMAND_RESPONSE_LIMIT: usize = 1024 * 1024;

/* Server không bật Agent Gateway (POST /session trả 404): dùng access token, hỏi lại sau khoảng này */
const LEGACY_RECHECK: Duration = Duration::from_secs(600);
/* Đổi JWT mới trước khi hết hạn chừng này */
const SESSION_REFRESH_MARGIN: u64 = 60;

/***
   Phiên xác thực với Control Plane:
   - Jwt: đi qua Agent Gateway, dùng JWT ngắn hạn đổi từ access token ở POST /session
   - Legacy: server không có gateway, gọi thẳng bằng access token dài hạn như cũ
*/
#[derive(Clone)]
enum Session {
    None,
    Jwt { token: String, refresh_at: Instant },
    Legacy { until: Instant },
}

pub struct RemoteClient {
    client: Client,
    server: String,
    token: String,
    timeout: u64,
    session: Mutex<Session>,
}

impl RemoteClient {
    pub fn new(server: &str, token: &str, timeout: u64) -> Result<Self> {
        validate_token(token)?;
        endpoint(server, "register")?;
        ensure!(timeout > 0, "Invalid HTTP timeout");

        let client = Client::builder()
            .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT))
            .timeout(Duration::from_secs(timeout))
            .redirect(Policy::none())
            .no_proxy()
            .build()?;

        Ok(Self { client, server: server.to_string(), token: token.to_string(), timeout, session: Mutex::new(Session::None) })
    }

    /* Gửi request bằng token cho trước (register, session dùng thẳng enrollment/access token) */
    fn send(&self, action: &str, token: &str, payload: &impl Serialize) -> Result<Response> {
        let url = endpoint(&self.server, action)?;
        let response = self.client.post(url)
            .bearer_auth(token)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(serde_json::to_vec(payload)?)
            .send()
            .map_err(|_| TransportError)?;
        Ok(response)
    }

    /* Gửi request đã xác thực: JWT qua gateway, hoặc access token ở chế độ cũ. JWT bị từ chối thì đổi JWT mới và thử lại 1 lần */
    fn post(&self, action: &str, payload: &impl Serialize) -> Result<Response> {
        let (token, jwt) = self.authorization()?;
        let response = self.send(action, &token, payload)?;

        if jwt && response.status() == StatusCode::UNAUTHORIZED {
            eprintln!("[WARN] [Remote/HTTP] Session rejected, requesting a new session");
            self.reset_session();
            let (token, _) = self.authorization()?;
            return self.send(action, &token, payload);
        }

        Ok(response)
    }

    /* Token dùng cho request hiện tại; true nếu là JWT của gateway */
    fn authorization(&self) -> Result<(String, bool)> {
        let now = Instant::now();
        let current = self.session.lock().unwrap_or_else(|error| error.into_inner()).clone();

        match current {
            Session::Jwt { token, refresh_at } if now < refresh_at => return Ok((token, true)),
            Session::Legacy { until } if now < until => return Ok((self.token.clone(), false)),
            _ => {}
        }

        let session = self.open_session()?;
        let result = match &session {
            Session::Jwt { token, .. } => (token.clone(), true),
            _ => (self.token.clone(), false),
        };

        *self.session.lock().unwrap_or_else(|error| error.into_inner()) = session;

        Ok(result)
    }

    /* POST /session: đổi access token lấy JWT. 404 = server không bật gateway */
    fn open_session(&self) -> Result<Session> {
        let response = self.send("session", &self.token, &EmptyPayload {})?;

        if response.status() == StatusCode::NOT_FOUND {
            eprintln!("[INFO] [Remote/HTTP] Agent Gateway not enabled, using direct access token");
            return Ok(Session::Legacy { until: Instant::now() + LEGACY_RECHECK });
        }

        let response = expect_status(response, StatusCode::OK)?;
        let session: SessionResponse = read_json(response, SMALL_RESPONSE_LIMIT)?;

        validate_token(&session.access_token)?;
        ensure!(session.expires_in > 0, "Invalid session lifetime");

        let lifetime = session.expires_in.saturating_sub(SESSION_REFRESH_MARGIN).max(session.expires_in / 2);

        eprintln!("[INFO] [Remote/HTTP] Gateway session opened, expires in {}s", session.expires_in);

        Ok(Session::Jwt { token: session.access_token, refresh_at: Instant::now() + Duration::from_secs(lifetime) })
    }

    fn reset_session(&self) {
        *self.session.lock().unwrap_or_else(|error| error.into_inner()) = Session::None;
    }

    /* JWT cho WebSocket của gateway; None nếu server không dùng gateway */
    pub fn gateway_token(&self) -> Result<Option<String>> {
        let (token, jwt) = self.authorization()?;
        Ok(jwt.then_some(token))
    }

    /* Bỏ JWT hiện tại (WebSocket bị từ chối 401) để lần sau đổi JWT mới */
    pub fn invalidate_session(&self) {
        self.reset_session();
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    pub fn register(&self, request: &RegistrationRequest) -> Result<RegistrationResponse> {
        let url = endpoint(&self.server, "register")?;
        eprintln!("[INFO] [Remote/HTTP] POST {url}");
        eprintln!("[INFO] [Remote/HTTP] Registration timeout: {}s", self.timeout);

        let started = Instant::now();
        let response = self.send("register", &self.token, request).context("Cannot register with Control Plane")?;

        eprintln!("[INFO] [Remote/HTTP] Received HTTP {} in {} ms", response.status(), started.elapsed().as_millis());
        let response = expect_status(response, StatusCode::CREATED)?;

        eprintln!("[INFO] [Remote/HTTP] Validating registration response");
        let result: RegistrationResponse = read_json(response, SMALL_RESPONSE_LIMIT)?;

        ensure!(!result.provider_id.is_nil(), "Invalid Provider ID");
        validate_access_token(&result.access_token)?;

        eprintln!("[INFO] [Remote/HTTP] Registration response validated");

        Ok(result)
    }

    pub fn heartbeat(&self, request: &HeartbeatRequest) -> Result<()> {
        expect_status(self.post("heartbeat", request)?, StatusCode::NO_CONTENT)?;
        Ok(())
    }

    pub fn claim(&self, provider_id: Uuid) -> Result<Option<RemoteCommand>> {
        ensure!(!provider_id.is_nil(), "Invalid Provider ID");

        let response = self.post("commands/claim", &EmptyPayload {})?;

        if response.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }

        let response = expect_status(response, StatusCode::OK)?;
        let command: RemoteCommand = read_json(response, COMMAND_RESPONSE_LIMIT)?;

        ensure!(!command.command_id.is_nil(), "Invalid Command ID");
        ensure!(command.provider_id == provider_id, "Command belongs to another Provider");
        ensure!(command.payload.is_object(), "Invalid command payload");

        eprintln!("[INFO] [Remote/HTTP] Received command {}: {:?}", command.command_id, command.action);

        Ok(Some(command))
    }

    pub fn ack(&self, command_id: Uuid) -> Result<()> {
        ensure!(!command_id.is_nil(), "Invalid Command ID");

        let action = format!("commands/{command_id}/ack");
        expect_status(self.post(&action, &EmptyPayload {})?, StatusCode::NO_CONTENT)?;

        eprintln!("[INFO] [Remote/HTTP] Command {command_id} acknowledged");

        Ok(())
    }

    pub fn result(&self, command_id: Uuid, result: &CommandResult) -> Result<()> {
        ensure!(!command_id.is_nil(), "Invalid Command ID");
        result.validate()?;

        let action = format!("commands/{command_id}/result");
        expect_status(self.post(&action, result)?, StatusCode::NO_CONTENT)?;

        eprintln!("[INFO] [Remote/HTTP] Command {command_id} result reported: {:?}", result.status);

        Ok(())
    }

    pub fn inventory(&self, snapshot: &InventorySnapshot) -> Result<()> {
        expect_status(self.post("inventory", snapshot)?, StatusCode::NO_CONTENT)?;
        Ok(())
    }
}

pub(super) fn endpoint(server: &str, action: &str) -> Result<Url> {
    let mut url = Url::parse(server).map_err(|_| anyhow::anyhow!("Invalid Control Plane URL"))?;
    let local = url.scheme() == "http" && url.host_str() == Some("127.0.0.1");

    ensure!(url.scheme() == "https" || local, "Control Plane requires HTTPS");
    ensure!(url.host_str().is_some(), "Invalid Control Plane URL");
    ensure!(url.username().is_empty() && url.password().is_none(), "Invalid Control Plane URL");
    ensure!(url.query().is_none() && url.fragment().is_none(), "Invalid Control Plane URL");
    ensure!(action.split('/').all(|part| !part.is_empty() && part != "." && part != ".."), "Invalid API action");

    url.path_segments_mut()
        .map_err(|_| anyhow::anyhow!("Invalid Control Plane URL"))?
        .pop_if_empty()
        .extend(["api", "v1", "agent"])
        .extend(action.split('/'));

    Ok(url)
}

fn expect_status(response: Response, expected: StatusCode) -> Result<Response> {
    let status = response.status();
    if status == expected {
        return Ok(response);
    }
    let retry_after = response.headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<u64>().ok());
    let response = read_json::<ErrorResponse>(response, SMALL_RESPONSE_LIMIT).ok();
    Err(HttpError { status, response, retry_after }.into())
}

pub(super) fn read_json<T: DeserializeOwned>(response: impl Read, limit: usize) -> Result<T> {
    let mut data = Vec::new();

    response.take(limit as u64 + 1).read_to_end(&mut data).map_err(|_| TransportError)?;

    ensure!(data.len() <= limit, "Control Plane response is too large");

    serde_json::from_slice(&data).map_err(|_| anyhow::anyhow!("Invalid Control Plane response"))
}

pub(super) fn validate_token(token: &str) -> Result<()> {
    ensure!(!token.is_empty() && token.len() <= 4096 && token.bytes().all(|b| b.is_ascii_graphic()), "Invalid authentication token");
    Ok(())
}

pub(super) fn validate_access_token(token: &str) -> Result<()> {
    validate_token(token)?;
    ensure!(token.len() >= 32, "Invalid access token");
    Ok(())
}