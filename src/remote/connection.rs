/***
   Module này chỉ chịu trách nhiệm quản lý Connection State, số lần thất bại liên tiếp và tính thời
   gian Retry. Không trực tiếp thực hiện HTTP Request.
*/
use std::time::Duration;

const INITIAL_BACKOFF_MS: u64 = 5000;
const MAX_BACKOFF_MS: u64 = 60000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ConnectionState {
    Connecting,
    Online,
    Reconnecting,
    AuthenticationRejected,
    Failed,
}

pub(super) struct Connection {
    state: ConnectionState,
    failures: u32,
}

impl Connection {
    pub fn new() -> Self {
        Self { state: ConnectionState::Connecting, failures: 0 }
    }

    pub fn state(&self) -> ConnectionState {
        self.state
    }

    pub fn failures(&self) -> u32 {
        self.failures
    }

    pub fn transition(&mut self, state: ConnectionState) {
        if self.state != state {
            eprintln!("[INFO] [Remote/Connection] {:?} -> {:?}", self.state, state);
            self.state = state;
        }
    }

    pub fn connected(&mut self) {
        self.failures = 0;
        self.transition(ConnectionState::Online);
    }

    pub fn disconnected(&mut self, retry_after: Option<u64>, jitter: u8) -> Duration {
        self.failures = self.failures.saturating_add(1);
        self.transition(ConnectionState::Reconnecting);

        retry_delay(self.failures, retry_after, jitter)
    }
}

pub(super) fn retry_delay(failures: u32, retry_after: Option<u64>, jitter: u8) -> Duration {
    let exponent = failures.saturating_sub(1).min(4);
    let base = (INITIAL_BACKOFF_MS * (1u64 << exponent)).min(MAX_BACKOFF_MS);
    let extra = base * u64::from(jitter) / 1275;
    let delay = Duration::from_millis((base + extra).min(MAX_BACKOFF_MS));

    delay.max(Duration::from_secs(retry_after.unwrap_or(0)))
}
