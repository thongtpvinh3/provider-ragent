/***
   Kênh WebSocket tới Agent Gateway (GET /api/v1/agent/ws).
   Gateway gửi {"type":"command_available"} khi server có command mới; Command Worker được đánh thức để claim
   ngay thay vì chờ lượt hỏi định kỳ. Đây chỉ là tín hiệu: command vẫn lấy bằng POST /commands/claim, nên
   WebSocket lỗi hay server không có gateway thì Command Worker quay về hỏi mỗi giây như cũ.
*/
use anyhow::{anyhow, Context, Result};
use std::{net::{TcpStream, ToSocketAddrs}, sync::{Arc, Condvar, Mutex}, thread::{self, JoinHandle}, time::Duration};
use tungstenite::{client::IntoClientRequest, handshake::HandshakeError, http::HeaderValue, Message};
use uuid::Uuid;
use crate::bootstrap::Runtime;
use super::{client::{self, RemoteClient, REQUEST_TIMEOUT}, connection, identity};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/* Gateway ping mỗi 25 giây; quá thời gian này không nhận gì coi như kết nối đã chết */
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const WRITE_TIMEOUT: Duration = Duration::from_secs(15);
/* Server không có gateway: thử lại sau khoảng này */
const UNSUPPORTED_RETRY: Duration = Duration::from_secs(300);

/* Trạng thái dùng chung giữa Notify Worker và Command Worker */
pub(crate) struct Notifier {
    state: Mutex<NotifyState>,
    signal: Condvar,
}

#[derive(Default)]
struct NotifyState {
    pending: bool,
    connected: bool,
}

impl Notifier {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { state: Mutex::new(NotifyState::default()), signal: Condvar::new() })
    }

    /* Có command mới: đánh thức Command Worker */
    pub fn notify(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.pending = true;
        self.signal.notify_all();
    }

    pub fn set_connected(&self, connected: bool) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.connected != connected {
            state.connected = connected;
            eprintln!("[INFO] [Remote/Notify] Push channel {}", if connected { "connected" } else { "disconnected" });
        }
    }

    pub fn connected(&self) -> bool {
        self.state.lock().unwrap_or_else(|error| error.into_inner()).connected
    }

    /***
       Chờ tới lượt claim tiếp theo: trả về ngay khi có thông báo, hoặc hết thời gian
       (`idle` khi chưa có WebSocket, `fallback` khi đang có WebSocket). Trả về true nếu được đánh thức.
    */
    pub fn wait(&self, idle: Duration, fallback: Duration) -> bool {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        let timeout = if state.connected { fallback } else { idle };
        let (mut state, _) = self.signal
            .wait_timeout_while(state, timeout, |state| !state.pending)
            .unwrap_or_else(|error| error.into_inner());
        let woken = state.pending;
        state.pending = false;
        woken
    }
}

pub(super) fn start(runtime: &Runtime, notifier: Arc<Notifier>) -> Result<JoinHandle<Result<()>>> {
    let root = runtime.data_dir.clone();

    Ok(thread::Builder::new().name("notify".into()).spawn(move || {
        let result = run(&root, &notifier);
        notifier.set_connected(false);
        if let Err(error) = &result {
            eprintln!("[ERROR] [Remote/Notify] Worker failed: {error:#}");
        }
        result
    })?)
}

enum Outcome {
    /* Kết nối được rồi bị đóng: kết nối lại ngay */
    Closed,
    /* Server không dùng gateway */
    Unsupported,
}

fn run(root: &std::path::Path, notifier: &Notifier) -> Result<()> {
    let identity = identity::load(root)?;
    let client = RemoteClient::new(&identity.control_plane_url, &identity.access_token, REQUEST_TIMEOUT)?;
    let mut failures = 0u32;

    eprintln!("[INFO] [Remote/Notify] Notify Worker started");

    loop {
        match listen(&client, notifier) {
            Ok(Outcome::Closed) => {
                failures = 0;
                notifier.set_connected(false);
            }
            Ok(Outcome::Unsupported) => {
                notifier.set_connected(false);
                thread::sleep(UNSUPPORTED_RETRY);
            }
            Err(error) => {
                notifier.set_connected(false);
                failures = failures.saturating_add(1);
                let delay = connection::retry_delay(failures, None, Uuid::new_v4().as_bytes()[0]);
                eprintln!("[WARN] [Remote/Notify] Push channel unavailable: {error:#}");
                eprintln!("[WARN] [Remote/Notify] Retry attempt {failures} in {} ms", delay.as_millis());
                thread::sleep(delay);
            }
        }
    }
}

/* Mở WebSocket và đọc tới khi kết nối đóng */
fn listen(client: &RemoteClient, notifier: &Notifier) -> Result<Outcome> {
    let Some(token) = client.gateway_token()? else {
        return Ok(Outcome::Unsupported);
    };

    let url = websocket_url(client.server())?;
    let mut request = url.as_str().into_client_request().context("Invalid WebSocket URL")?;
    request.headers_mut().insert("Authorization", HeaderValue::from_str(&format!("Bearer {token}"))?);

    let host = url.host_str().ok_or_else(|| anyhow!("Invalid Control Plane URL"))?;
    let port = url.port_or_known_default().ok_or_else(|| anyhow!("Invalid Control Plane URL"))?;
    let address = (host, port).to_socket_addrs()?.next().ok_or_else(|| anyhow!("Cannot resolve {host}"))?;

    let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).context("Cannot connect to Agent Gateway")?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;

    let (mut socket, _) = match tungstenite::client_tls_with_config(request, stream, None, None) {
        Ok(connected) => connected,
        Err(HandshakeError::Failure(tungstenite::Error::Http(response))) => {
            let status = response.status().as_u16();
            if status == 404 {
                return Ok(Outcome::Unsupported);
            }
            if status == 401 {
                client.invalidate_session();
            }
            return Err(anyhow!("Agent Gateway rejected WebSocket with HTTP {status}"));
        }
        Err(HandshakeError::Failure(error)) => return Err(anyhow!(error).context("WebSocket handshake failed")),
        Err(HandshakeError::Interrupted(_)) => return Err(anyhow!("WebSocket handshake interrupted")),
    };

    notifier.set_connected(true);
    // Có thể đã có command xếp hàng trong lúc chưa kết nối
    notifier.notify();

    loop {
        match socket.read() {
            Ok(Message::Text(text)) => {
                if is_command_available(text.as_str()) {
                    eprintln!("[INFO] [Remote/Notify] Command available");
                    notifier.notify();
                }
            }
            Ok(Message::Ping(_)) => {
                // tungstenite tự xếp hàng Pong, flush để gửi đi ngay
                socket.flush().ok();
            }
            Ok(Message::Close(frame)) => {
                if let Some(frame) = frame {
                    eprintln!("[INFO] [Remote/Notify] Push channel closed: {} {}", u16::from(frame.code), frame.reason.as_str());
                }
                return Ok(Outcome::Closed);
            }
            Ok(_) => {}
            Err(tungstenite::Error::ConnectionClosed | tungstenite::Error::AlreadyClosed) => return Ok(Outcome::Closed),
            Err(error) => return Err(anyhow!(error).context("Push channel lost")),
        }
    }
}

/* https://host/... -> wss://host/.../api/v1/agent/ws (http chỉ cho 127.0.0.1 như client) */
pub(super) fn websocket_url(server: &str) -> Result<reqwest::Url> {
    let mut url = client::endpoint(server, "ws")?;
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme).map_err(|_| anyhow!("Invalid Control Plane URL"))?;
    Ok(url)
}

fn is_command_available(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|value| value.get("type").and_then(|kind| kind.as_str()).map(|kind| kind == "command_available"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn test_websocket_url() {
        assert_eq!(websocket_url("https://cockpit.example.com").unwrap().as_str(), "wss://cockpit.example.com/api/v1/agent/ws");
        assert_eq!(websocket_url("https://cockpit.example.com/").unwrap().as_str(), "wss://cockpit.example.com/api/v1/agent/ws");
        assert_eq!(websocket_url("http://127.0.0.1:18081").unwrap().as_str(), "ws://127.0.0.1:18081/api/v1/agent/ws");
        assert!(websocket_url("http://cockpit.example.com").is_err());
    }

    #[test]
    fn test_command_available_message() {
        assert!(is_command_available(r#"{"type":"command_available"}"#));
        assert!(!is_command_available(r#"{"type":"hello"}"#));
        assert!(!is_command_available("command_available"));
    }

    #[test]
    fn test_notifier_wakes_waiter() {
        let notifier = Notifier::new();
        let waiter = notifier.clone();
        let started = Instant::now();
        let handle = thread::spawn(move || waiter.wait(Duration::from_secs(5), Duration::from_secs(5)));

        thread::sleep(Duration::from_millis(50));
        notifier.notify();

        assert!(handle.join().unwrap());
        assert!(started.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn test_notifier_pending_before_wait() {
        let notifier = Notifier::new();
        notifier.notify();
        assert!(notifier.wait(Duration::from_secs(5), Duration::from_secs(5)));
        // Đã xử lý thông báo: lần chờ sau hết giờ bình thường
        assert!(!notifier.wait(Duration::from_millis(10), Duration::from_millis(10)));
    }

    /***
       Chạy với server + Agent Gateway thật (cần provider đã đăng ký):
       RAGENT_PROVIDER_ID=... RAGENT_ACCESS_TOKEN=... RAGENT_ADMIN_TOKEN=... \
       cargo test --lib test_gateway_contract -- --ignored
    */
    #[test]
    #[ignore]
    fn test_gateway_contract() {
        use crate::remote::model::HeartbeatRequest;

        let env = |name: &str, default: &str| std::env::var(name).unwrap_or_else(|_| default.to_string());
        let gateway = env("RAGENT_GATEWAY_URL", "http://127.0.0.1:18091");
        let server = env("RAGENT_SERVER_URL", "http://127.0.0.1:18090");
        let provider: Uuid = env("RAGENT_PROVIDER_ID", "").parse().unwrap();
        let token = env("RAGENT_ACCESS_TOKEN", "");
        let admin = env("RAGENT_ADMIN_TOKEN", "");

        // HTTP qua gateway: client tự đổi access token lấy JWT ở lần gọi đầu
        let client = RemoteClient::new(&gateway, &token, REQUEST_TIMEOUT).unwrap();
        client.heartbeat(&HeartbeatRequest::idle(provider)).unwrap();
        assert!(client.gateway_token().unwrap().is_some());
        assert!(client.claim(provider).unwrap().is_none());

        // WebSocket
        let notifier = Notifier::new();
        let listener = notifier.clone();
        let ws_client = RemoteClient::new(&gateway, &token, REQUEST_TIMEOUT).unwrap();
        thread::spawn(move || {
            let _ = listen(&ws_client, &listener);
        });

        let started = Instant::now();
        while !notifier.connected() {
            assert!(started.elapsed() < Duration::from_secs(5), "WebSocket did not connect");
            thread::sleep(Duration::from_millis(50));
        }
        // Vừa kết nối luôn đánh thức một lần để claim command có thể đã xếp hàng
        assert!(notifier.wait(Duration::from_secs(1), Duration::from_secs(1)));

        let status = reqwest::blocking::Client::new()
            .post(format!("{server}/api/admin/providers/{provider}/refresh"))
            .bearer_auth(&admin)
            .send()
            .unwrap()
            .status();
        assert_eq!(status.as_u16(), 202);

        let started = Instant::now();
        assert!(notifier.wait(Duration::from_secs(5), Duration::from_secs(5)), "No push notification");
        eprintln!("Push notification received after {} ms", started.elapsed().as_millis());

        let command = client.claim(provider).unwrap().expect("Command should be claimable");
        assert_eq!(command.provider_id, provider);
    }

    /* Server chưa bật gateway (POST /session -> 404): agent vẫn chạy bằng access token như cũ */
    #[test]
    #[ignore]
    fn test_direct_server_fallback() {
        use crate::remote::model::HeartbeatRequest;

        let server = std::env::var("RAGENT_DIRECT_URL").unwrap_or_else(|_| "http://127.0.0.1:18092".into());
        let provider: Uuid = std::env::var("RAGENT_PROVIDER_ID").unwrap().parse().unwrap();
        let token = std::env::var("RAGENT_ACCESS_TOKEN").unwrap();

        let client = RemoteClient::new(&server, &token, REQUEST_TIMEOUT).unwrap();
        client.heartbeat(&HeartbeatRequest::idle(provider)).unwrap();
        assert!(client.gateway_token().unwrap().is_none());

        let notifier = Notifier::new();
        assert!(matches!(listen(&client, &notifier), Ok(Outcome::Unsupported)));
        assert!(!notifier.connected());
    }

    #[test]
    fn test_notifier_timeout_depends_on_connection() {
        let notifier = Notifier::new();

        let started = Instant::now();
        assert!(!notifier.wait(Duration::from_millis(20), Duration::from_secs(5)));
        assert!(started.elapsed() < Duration::from_secs(1));

        notifier.set_connected(true);
        let started = Instant::now();
        assert!(!notifier.wait(Duration::from_secs(5), Duration::from_millis(20)));
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
