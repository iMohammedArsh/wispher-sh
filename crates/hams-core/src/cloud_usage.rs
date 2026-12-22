//! How much of Hams cloud this account has used: words in a 5-hour session and in a week.
//!
//! Hams cloud (speech on Hams' own server) is limited in words, like Claude's usage meters, and
//! the limit belongs to the account, so the phone and the Mac show the same numbers. The
//! server counts (`workers/speech-fallback/src/words.js`); this only asks it, with the account's
//! sign-in, for the numbers. The sign-in goes to Hams cloud's address and nowhere else, and
//! nothing a person said is sent: it is one `GET` that carries no body.
//!
//! The last answer is kept per account in the store, so the meter shows something offline,
//! marked with when it was true. Speech on the device and a person's own AI never count here.

use std::sync::OnceLock;
use std::time::Duration;

use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::account::SESSION_ACCOUNT;
use crate::error::{AppError, AppResult};
use crate::settings::SecretCache;
use crate::store::Store;

/// One window: words used out of the limit, and when it ends (unix seconds; none until it starts).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CloudMeter {
    pub used: u32,
    pub limit: u32,
    pub resets_at: Option<i64>,
}

impl CloudMeter {
    /// Whole percent used, 0 to 100 (a window with no limit reads as full).
    pub fn percent(&self) -> u32 {
        if self.limit == 0 {
            return 100;
        }
        ((u64::from(self.used) * 100) / u64::from(self.limit)).min(100) as u32
    }

    pub fn left(&self) -> u32 {
        self.limit.saturating_sub(self.used)
    }

    pub fn full(&self) -> bool {
        self.used >= self.limit
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CloudUsage {
    pub plan: String,
    /// The 5-hour window.
    pub session: CloudMeter,
    pub week: CloudMeter,
    /// The server lets this account empty its own meters (accounts that test Hams).
    #[serde(default)]
    pub can_reset: bool,
    /// Unix seconds when the server said this, so an offline copy can say how old it is.
    #[serde(default)]
    pub fetched_at: i64,
}

fn key(account_id: &str) -> String {
    format!("cloud_usage:{account_id}")
}

/// The last numbers the server gave for this account, if any.
pub fn cached(store: &Store, account_id: &str) -> Option<CloudUsage> {
    store.get_json::<CloudUsage>(&key(account_id)).ok().flatten()
}

/// Forget the kept numbers (for example when the account is deleted).
pub fn forget(store: &Store, account_id: &str) {
    let _ = store.set_json::<Option<CloudUsage>>(&key(account_id), &None);
}

fn number(value: &Value) -> u32 {
    value.as_u64().map_or(0, |n| n.min(u64::from(u32::MAX)) as u32)
}

fn meter(value: &Value) -> CloudMeter {
    CloudMeter {
        used: number(&value["used"]),
        limit: number(&value["limit"]),
        resets_at: value["resets_at"].as_i64(),
    }
}

/// The server's answer as numbers. Anything that isn't the expected shape is not trusted.
pub fn parse(body: &Value, now: i64) -> Option<CloudUsage> {
    if !body["session"].is_object() || !body["week"].is_object() {
        return None;
    }
    // A plan name is shown nowhere but is kept short and plain.
    let plan: String = body["plan"].as_str().unwrap_or("free").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(24).collect();
    Some(CloudUsage { plan, session: meter(&body["session"]), week: meter(&body["week"]), can_reset: body["can_reset"].as_bool().unwrap_or(false), fetched_at: now })
}

fn client() -> AppResult<&'static Client> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .timeout(Duration::from_secs(10))
                .connect_timeout(Duration::from_secs(5))
                // A redirect could move the sign-in to another host.
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(concat!("Hams/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| AppError::Other(format!("could not start the network client: {e}")))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Asks Hams cloud (at `base`) for this account's numbers and keeps them.
pub async fn fetch_from(base: &str, store: &Store, secrets: &SecretCache, account_id: &str) -> AppResult<CloudUsage> {
    ask(base, false, store, secrets, account_id).await
}

/// Empties this account's meters, where the server allows it, and keeps the new numbers.
pub async fn reset_at(base: &str, store: &Store, secrets: &SecretCache, account_id: &str) -> AppResult<CloudUsage> {
    ask(base, true, store, secrets, account_id).await
}

/// [`reset_at`] at Hams cloud's own address.
pub async fn reset(store: &Store, secrets: &SecretCache, account_id: &str) -> AppResult<CloudUsage> {
    reset_at(&crate::stt::cloud_url(), store, secrets, account_id).await
}

async fn ask(base: &str, reset: bool, store: &Store, secrets: &SecretCache, account_id: &str) -> AppResult<CloudUsage> {
    let Some(token) = secrets.get_account(SESSION_ACCOUNT) else {
        return Err(AppError::Other("Sign in to see your Hams cloud usage.".into()));
    };
    let url = format!("{}/v1/usage", base.trim_end_matches('/'));
    let request = if reset { client()?.post(format!("{url}/reset")) } else { client()?.get(url) };
    let response = request
        .bearer_auth(token)
        .send()
        .await
        .map_err(|_| AppError::Other("Can't reach Hams cloud. Check your internet.".into()))?;
    let status = response.status();
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(AppError::Other("Hams cloud didn't accept your sign-in. Sign out and sign in again.".into()));
    }
    if !status.is_success() {
        return Err(AppError::Other("Hams cloud can't show your usage right now.".into()));
    }
    let body = response.json::<Value>().await.unwrap_or(Value::Null);
    let usage = parse(&body, now()).ok_or_else(|| AppError::Other("Hams cloud can't show your usage right now.".into()))?;
    store.set_json(&key(account_id), &usage)?;
    Ok(usage)
}

/// [`fetch_from`] at Hams cloud's own address.
pub async fn fetch(store: &Store, secrets: &SecretCache, account_id: &str) -> AppResult<CloudUsage> {
    fetch_from(&crate::stt::cloud_url(), store, secrets, account_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn sample() -> Value {
        json!({
            "plan": "free",
            "session": { "used": 1240, "limit": 3000, "resets_at": 1_800_000_000 },
            "week": { "used": 5000, "limit": 25000, "resets_at": null },
        })
    }

    #[test]
    fn the_servers_numbers_are_read() {
        let usage = parse(&sample(), 42).unwrap();
        assert_eq!(usage.plan, "free");
        assert_eq!(usage.session, CloudMeter { used: 1240, limit: 3000, resets_at: Some(1_800_000_000) });
        assert_eq!(usage.week.resets_at, None);
        assert_eq!(usage.fetched_at, 42);
    }

    #[test]
    fn an_answer_of_the_wrong_shape_is_not_trusted() {
        assert!(parse(&json!({}), 1).is_none());
        assert!(parse(&json!({ "session": 1, "week": 2 }), 1).is_none());
        // Odd numbers don't crash or overflow.
        let odd = parse(&json!({ "plan": "pro plan!\n", "session": { "used": -5, "limit": 1e20 }, "week": {} }), 1).unwrap();
        assert_eq!(odd.plan, "proplan");
        assert_eq!(odd.session.used, 0);
        assert_eq!(odd.week, CloudMeter::default());
    }

    #[test]
    fn percent_and_what_is_left() {
        let meter = CloudMeter { used: 1240, limit: 3000, resets_at: None };
        assert_eq!(meter.percent(), 41);
        assert_eq!(meter.left(), 1760);
        assert!(!meter.full());
        let over = CloudMeter { used: 3050, limit: 3000, resets_at: Some(1) };
        assert_eq!((over.percent(), over.left(), over.full()), (100, 0, true));
        assert_eq!(CloudMeter { used: 0, limit: 0, resets_at: None }.percent(), 100);
    }

    /// A server that answers one request with `status` and `body`, and sends back what it was asked.
    async fn serve(status: &str, body: String) -> (String, tokio::task::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let status = status.to_string();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let n = socket.read(&mut buffer).await.unwrap();
            let reply = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
            socket.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&buffer[..n]).to_string()
        });
        (base, task)
    }

    #[derive(Default)]
    struct MemorySecrets(parking_lot::Mutex<std::collections::HashMap<String, String>>);
    impl crate::settings::SecretStore for MemorySecrets {
        fn get(&self, account: &str) -> Option<String> {
            self.0.lock().get(account).cloned()
        }
        fn set(&self, account: &str, value: &str) -> AppResult<()> {
            self.0.lock().insert(account.into(), value.into());
            Ok(())
        }
    }

    fn secrets() -> SecretCache {
        SecretCache::new(std::sync::Arc::new(MemorySecrets::default()))
    }

    fn rig() -> (Store, SecretCache) {
        let store = Store::open_in_memory().unwrap();
        let secrets = secrets();
        secrets.set_account(SESSION_ACCOUNT, "session-token").unwrap();
        (store, secrets)
    }

    #[tokio::test]
    async fn it_asks_the_server_with_the_sign_in_and_keeps_the_answer_per_account() {
        let (store, secrets) = rig();
        let (base, asked) = serve("200 OK", sample().to_string()).await;
        let usage = fetch_from(&base, &store, &secrets, "acct-1").await.unwrap();
        assert_eq!(usage.session.used, 1240);
        let request = asked.await.unwrap();
        assert!(request.starts_with("GET /v1/usage HTTP/1.1"), "{request}");
        assert!(request.to_lowercase().contains("authorization: bearer session-token"));
        assert!(!request.contains("session-token HTTP"), "the sign-in is not in the address");
        assert_eq!(cached(&store, "acct-1"), Some(usage));
        assert_eq!(cached(&store, "acct-2"), None, "another account never sees these numbers");
        forget(&store, "acct-1");
        assert_eq!(cached(&store, "acct-1"), None);
    }

    #[tokio::test]
    async fn a_refused_sign_in_and_a_down_server_say_so_and_keep_the_old_numbers() {
        let (store, secrets) = rig();
        let (base, _) = serve("200 OK", sample().to_string()).await;
        fetch_from(&base, &store, &secrets, "acct-1").await.unwrap();

        let (base, _) = serve("401 Unauthorized", "{}".into()).await;
        let error = fetch_from(&base, &store, &secrets, "acct-1").await.unwrap_err();
        assert!(error.user_message().contains("didn't accept your sign-in"));

        let (base, _) = serve("503 Service Unavailable", "{}".into()).await;
        assert!(fetch_from(&base, &store, &secrets, "acct-1").await.is_err());

        let error = fetch_from("http://127.0.0.1:1", &store, &secrets, "acct-1").await.unwrap_err();
        assert!(error.user_message().contains("Can't reach Hams cloud"));
        assert_eq!(cached(&store, "acct-1").unwrap().session.used, 1240, "a failure leaves the last numbers");
    }

    #[tokio::test]
    async fn a_redirect_does_not_carry_the_sign_in_anywhere() {
        let (store, secrets) = rig();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 4096];
            let _ = socket.read(&mut buffer).await;
            let _ = socket.write_all(b"HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/evil\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").await;
        });
        assert!(fetch_from(&base, &store, &secrets, "acct-1").await.is_err());
    }

    #[tokio::test]
    async fn without_a_sign_in_nothing_is_asked() {
        let store = Store::open_in_memory().unwrap();
        let secrets = secrets();
        let error = fetch_from("http://127.0.0.1:1", &store, &secrets, "acct-1").await.unwrap_err();
        assert!(error.user_message().contains("Sign in"));
    }
}
