//! The Hams account: who is signed in on this device.
//!
//! Sign-in is required before dictating, and that is all it controls. The server keeps the
//! account record (email, name, plan, devices, email choice) and, once the person asks for one,
//! a short writing-style guide (`mystyle`); nothing dictated or typed is ever sent.
//! Once signed in, Hams works offline: only the server saying 401 signs a device out.
//!
//! The session token lives in the keychain, never in settings or diagnostics. The cached
//! account and this install's random id are in the store's key/value table.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::{Mutex, RwLock};
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::controller::Access;
use crate::error::{AppError, AppResult};
use crate::mystyle::{StyleProfile, StyleStats};
use crate::settings::SecretCache;
use crate::store::Store;

/// Keychain account for the session token.
pub const SESSION_ACCOUNT: &str = "hams-session";
const API_URL: &str = "https://api.wusla.co";
/// OAuth client ids from Google Cloud (not secrets). Empty hides Google sign-in.
pub const GOOGLE_DESKTOP_CLIENT_ID: &str = "134803201945-oh75qsne843qha9i4p0i5drr93ue89o5.apps.googleusercontent.com";
/// Android asks the system for an ID token for this (web) client.
pub const GOOGLE_WEB_CLIENT_ID: &str = "";
const ACCOUNT_KEY: &str = "account";
const DEVICE_KEY: &str = "device_id";
const REFRESH_EVERY: Duration = Duration::from_secs(12 * 3600);

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Account {
    pub id: String,
    pub email: String,
    #[serde(default)]
    pub name: String,
    pub plan: String,
    #[serde(default)]
    pub prefs: EmailPrefs,
    #[serde(default)]
    pub devices: Vec<SignedInDevice>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct EmailPrefs {
    /// Product news by email. Off unless the user turns it on.
    pub news: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SignedInDevice {
    pub id: String,
    pub platform: String,
    pub name: String,
    #[serde(default)]
    pub app_version: String,
    /// Unix seconds.
    pub last_used_at: u32,
    /// This device.
    pub current: bool,
}

/// The writing style the account holds: a few sentences and some plain counts, never messages.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct RemoteStyle {
    pub guide: String,
    #[serde(default)]
    pub stats: StyleStats,
    pub studied_at: i64,
    /// Unix seconds, on the server's clock.
    pub updated_at: i64,
}

/// What this install tells the server about itself.
#[derive(Debug, Clone)]
pub struct ThisDevice {
    /// `macos`, `windows`, `linux`, `android` or `ios`.
    pub platform: String,
    pub name: String,
    pub app_version: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum AccountError {
    #[error("Couldn't reach Hams. Check your internet connection and try again.")]
    Unreachable,
    #[error("You're signed out. Sign in again.")]
    SignedOut,
    /// The server's own message, or why this device couldn't keep the sign-in.
    #[error("{0}")]
    Rejected(String),
}

impl From<AccountError> for AppError {
    fn from(e: AccountError) -> Self {
        AppError::Other(e.to_string())
    }
}

pub type AccountResult<T> = Result<T, AccountError>;

type Listener = Box<dyn Fn() + Send + Sync>;

pub struct AccountState {
    client: Client,
    base: String,
    store: Arc<Store>,
    secrets: Arc<SecretCache>,
    device: ThisDevice,
    device_id: String,
    current: RwLock<Option<Account>>,
    /// Goes up at every sign-in and sign-out, so a late answer for an earlier session is ignored.
    generation: AtomicU64,
    /// Held while the token and the cached account change together.
    writing: Mutex<()>,
    listener: RwLock<Option<Listener>>,
}

/// The server to talk to. Only debug builds can be pointed elsewhere (`HAMS_API_URL`),
/// and plain http only to this computer or the Android emulator's host.
pub fn api_url() -> String {
    let local = |url: &str| ["http://127.0.0.1:", "http://localhost:", "http://10.0.2.2:", "https://"].iter().any(|p| url.starts_with(p));
    std::env::var("HAMS_API_URL")
        .ok()
        .filter(|url| cfg!(debug_assertions) && local(url))
        .unwrap_or_else(|| API_URL.into())
}

fn random_id() -> AppResult<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| AppError::Other(format!("no random numbers: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

impl AccountState {
    pub fn load(store: Arc<Store>, secrets: Arc<SecretCache>, device: ThisDevice, base: String) -> AppResult<Arc<Self>> {
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none()) // a redirect could move the token to another host
            .user_agent(concat!("Hams/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::Other(format!("could not start the network client: {e}")))?;
        let device_id = match store.get_json::<String>(DEVICE_KEY)? {
            Some(id) => id,
            None => {
                let id = random_id()?;
                store.set_json(DEVICE_KEY, &id)?;
                id
            }
        };
        // The token is not read here: on macOS that can ask for the login password.
        let cached = store.get_json::<Option<Account>>(ACCOUNT_KEY).unwrap_or_default().flatten();
        Ok(Arc::new(Self {
            client,
            base: base.trim_end_matches('/').to_string(),
            store,
            secrets,
            device,
            device_id,
            current: RwLock::new(cached),
            generation: AtomicU64::new(0),
            writing: Mutex::new(()),
            listener: RwLock::new(None),
        }))
    }

    /// Called after the account changes, including a sign-out the server asked for.
    pub fn on_change(&self, listener: impl Fn() + Send + Sync + 'static) {
        *self.listener.write() = Some(Box::new(listener));
    }

    pub fn account(&self) -> Option<Account> {
        self.current.read().clone()
    }

    fn changed(&self) {
        if let Some(listener) = self.listener.read().as_ref() {
            listener();
        }
    }

    fn device_json(&self) -> Value {
        json!({
            "id": self.device_id,
            "platform": self.device.platform,
            "name": self.device.name,
            "app_version": self.device.app_version,
        })
    }

    async fn send(&self, method: Method, path: &str, token: Option<&str>, body: Option<Value>) -> AccountResult<Value> {
        let mut request = self.client.request(method, format!("{}{path}", self.base)).header("x-hams-version", &self.device.app_version);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|_| AccountError::Unreachable)?;
        let status = response.status();
        let value = response.json::<Value>().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(value);
        }
        // 401 on a call that carried a token means that session is over. Without a token it
        // is just a refused sign-in.
        if status == StatusCode::UNAUTHORIZED && token.is_some() {
            return Err(AccountError::SignedOut);
        }
        if status.is_server_error() && status != StatusCode::SERVICE_UNAVAILABLE {
            return Err(AccountError::Unreachable);
        }
        match value.pointer("/error/message").and_then(Value::as_str) {
            Some(message) => Err(AccountError::Rejected(message.to_string())),
            None => Err(AccountError::Unreachable),
        }
    }

    /// A call for the signed-in user. A 401 signs this device out.
    async fn signed(&self, method: Method, path: &str, body: Option<Value>) -> AccountResult<Value> {
        let generation = self.generation.load(Ordering::SeqCst);
        let Some(token) = self.secrets.get_account(SESSION_ACCOUNT) else {
            return Err(AccountError::Rejected("This device lost its sign-in. Sign out and sign in again.".into()));
        };
        let result = self.send(method, path, Some(&token), body).await;
        if matches!(result, Err(AccountError::SignedOut)) {
            self.forget(Some(generation));
        }
        result
    }

    /// Saves the account the server just described, unless the session changed meanwhile.
    fn keep(&self, value: Value, generation: u64) -> AccountResult<Account> {
        let account: Account = serde_json::from_value(value).map_err(|_| AccountError::Unreachable)?;
        let changed = {
            let _writing = self.writing.lock();
            if self.generation.load(Ordering::SeqCst) != generation {
                return Err(AccountError::SignedOut);
            }
            self.store.set_json(ACCOUNT_KEY, &Some(&account)).map_err(|e| AccountError::Rejected(e.to_string()))?;
            let mut current = self.current.write();
            let changed = current.as_ref() != Some(&account);
            *current = Some(account.clone());
            changed
        };
        if changed {
            self.changed();
        }
        Ok(account)
    }

    /// Removes the token and the cached account. History, words and settings stay.
    /// With `only_if`, does nothing if the session has changed since.
    fn forget(&self, only_if: Option<u64>) {
        {
            let _writing = self.writing.lock();
            if only_if.is_some_and(|g| g != self.generation.load(Ordering::SeqCst)) {
                return;
            }
            self.generation.fetch_add(1, Ordering::SeqCst);
            if let Err(error) = self.secrets.set_account(SESSION_ACCOUNT, "") {
                tracing::warn!("Couldn't remove the session token: {error}");
            }
            if let Err(error) = self.store.set_json(ACCOUNT_KEY, &None::<Account>) {
                tracing::warn!("Couldn't clear the cached account: {error}");
            }
            *self.current.write() = None;
        }
        self.changed();
    }

    async fn sign_in(&self, path: &str, mut body: Value) -> AccountResult<Account> {
        body["device"] = self.device_json();
        let answer = self.send(Method::POST, path, None, Some(body)).await?;
        let token = answer["session_token"].as_str().ok_or(AccountError::Unreachable)?;
        let generation = {
            let _writing = self.writing.lock();
            self.secrets
                .set_account(SESSION_ACCOUNT, token)
                .map_err(|e| AccountError::Rejected(format!("Couldn't save your sign-in on this device. {e}")))?;
            self.generation.fetch_add(1, Ordering::SeqCst) + 1
        };
        self.keep(answer["account"].clone(), generation)
    }

    /// Emails a six-digit code.
    pub async fn email_start(&self, email: &str) -> AccountResult<()> {
        self.send(Method::POST, "/v1/auth/email/start", None, Some(json!({ "email": email }))).await.map(drop)
    }

    pub async fn email_verify(&self, email: &str, code: &str) -> AccountResult<Account> {
        self.sign_in("/v1/auth/email/verify", json!({ "email": email, "code": code })).await
    }

    /// Android: an ID token from the system's Google sign-in, with the nonce it was asked with.
    pub async fn google_id_token(&self, id_token: &str, nonce: &str) -> AccountResult<Account> {
        self.sign_in("/v1/auth/google", json!({ "id_token": id_token, "nonce": nonce })).await
    }

    /// Desktop: the code from the browser redirect; the server swaps it with Google.
    pub async fn google_code(&self, code: &str, verifier: &str, redirect_uri: &str) -> AccountResult<Account> {
        self.sign_in("/v1/auth/google", json!({ "code": code, "code_verifier": verifier, "redirect_uri": redirect_uri })).await
    }

    /// Asks the server for the account. Offline keeps what's cached; 401 signs out.
    pub async fn refresh(&self) -> AccountResult<()> {
        if self.account().is_none() {
            return Ok(());
        }
        let generation = self.generation.load(Ordering::SeqCst);
        let value = self.signed(Method::GET, "/v1/me", None).await?;
        self.keep(value, generation).map(drop)
    }

    /// Refreshes now and then every 12 hours. Run it on the app's runtime.
    pub async fn keep_fresh(self: Arc<Self>) {
        loop {
            if let Err(error) = self.refresh().await {
                tracing::debug!("Account refresh: {error}");
            }
            tokio::time::sleep(REFRESH_EVERY).await;
        }
    }

    async fn update(&self, method: Method, path: &str, body: Option<Value>) -> AccountResult<Account> {
        let generation = self.generation.load(Ordering::SeqCst);
        let value = self.signed(method, path, body).await?;
        self.keep(value, generation)
    }

    pub async fn set_name(&self, name: &str) -> AccountResult<Account> {
        self.update(Method::PATCH, "/v1/me", Some(json!({ "name": name }))).await
    }

    pub async fn set_news(&self, news: bool) -> AccountResult<Account> {
        self.update(Method::PUT, "/v1/me/email-prefs", Some(json!({ "news": news }))).await
    }

    pub async fn sign_out_device(&self, id: &str) -> AccountResult<Account> {
        // The server's ids are UUIDs; anything else must not be able to shape the path.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(AccountError::Rejected("Unknown device.".into()));
        }
        self.update(Method::DELETE, &format!("/v1/sessions/{id}"), None).await
    }

    /// Signs this device out, even offline (the server's session then expires by itself).
    pub async fn sign_out(&self) {
        if let Some(token) = self.secrets.get_account(SESSION_ACCOUNT) {
            if let Err(error) = self.send(Method::POST, "/v1/auth/signout", Some(&token), None).await {
                tracing::debug!("Sign-out didn't reach the server: {error}");
            }
        }
        self.forget(None);
    }

    /// The writing style saved with the account, if any (see `mystyle`).
    pub async fn style_get(&self) -> AccountResult<Option<RemoteStyle>> {
        let value = self.signed(Method::GET, "/v1/me/style", None).await?;
        Ok(serde_json::from_value(value["style"].clone()).ok())
    }

    /// Saves the style guide and its numbers with the account. Returns what the server now holds.
    pub async fn style_put(&self, guide: &str, profile: &StyleProfile) -> AccountResult<RemoteStyle> {
        let body = json!({ "guide": guide, "stats": profile.stats, "studied_at": profile.studied_at });
        let value = self.signed(Method::PUT, "/v1/me/style", Some(body)).await?;
        serde_json::from_value(value["style"].clone()).map_err(|_| AccountError::Unreachable)
    }

    pub async fn style_delete(&self) -> AccountResult<()> {
        self.signed(Method::DELETE, "/v1/me/style", None).await.map(drop)
    }

    /// Deletes the account on the server. Signs out only once the server has done it.
    pub async fn delete(&self) -> AccountResult<()> {
        self.signed(Method::DELETE, "/v1/me", None).await?;
        self.forget(None);
        Ok(())
    }
}

impl Access for AccountState {
    fn signed_in(&self) -> bool {
        self.current.read().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SecretStore;
    use std::collections::{HashMap, VecDeque};
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[derive(Default)]
    struct MemorySecrets(Mutex<HashMap<String, String>>);
    impl SecretStore for MemorySecrets {
        fn get(&self, account: &str) -> Option<String> {
            self.0.lock().get(account).cloned()
        }
        fn set(&self, account: &str, value: &str) -> AppResult<()> {
            if value.is_empty() {
                self.0.lock().remove(account);
            } else {
                self.0.lock().insert(account.into(), value.into());
            }
            Ok(())
        }
    }

    /// Answers each request with the next canned (status, body) and records the requests.
    struct Server {
        url: String,
        requests: Arc<Mutex<Vec<String>>>,
        answers: Arc<Mutex<VecDeque<(u16, String)>>>,
    }

    async fn server() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let answers = Arc::new(Mutex::new(VecDeque::<(u16, String)>::new()));
        let (seen, queue) = (requests.clone(), answers.clone());
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let mut data = Vec::new();
                let mut buffer = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buffer).await.unwrap_or(0);
                    data.extend_from_slice(&buffer[..n]);
                    let text = String::from_utf8_lossy(&data);
                    let Some(head) = text.find("\r\n\r\n") else {
                        if n == 0 { break } else { continue }
                    };
                    let length: usize = text[..head]
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                        .unwrap_or(0);
                    if data.len() >= head + 4 + length || n == 0 {
                        break;
                    }
                }
                seen.lock().push(String::from_utf8_lossy(&data).into_owned());
                let (status, body) = queue.lock().pop_front().unwrap_or((500, "{}".into()));
                let reply = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\nlocation: /elsewhere\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(reply.as_bytes()).await;
            }
        });
        Server { url, requests, answers }
    }

    impl Server {
        fn answer(&self, status: u16, body: Value) {
            self.answers.lock().push_back((status, body.to_string()));
        }
    }

    fn account_json(news: bool) -> Value {
        json!({ "id": "u1", "email": "a@example.com", "name": "", "plan": "free", "created_at": 1, "prefs": { "news": news },
                "devices": [{ "id": "s1", "platform": "macos", "name": "Mac", "app_version": "2", "last_used_at": 5, "current": true }] })
    }

    struct Fixture {
        state: Arc<AccountState>,
        server: Server,
        secrets: Arc<MemorySecrets>,
        store: Arc<Store>,
        changes: Arc<AtomicUsize>,
    }

    fn load(store: Arc<Store>, secrets: Arc<MemorySecrets>, url: &str) -> Arc<AccountState> {
        let device = ThisDevice { platform: "macos".into(), name: "Mac".into(), app_version: "2".into() };
        AccountState::load(store, Arc::new(SecretCache::new(secrets)), device, url.into()).unwrap()
    }

    async fn fixture() -> Fixture {
        let server = server().await;
        let store = Arc::new(Store::open_in_memory().unwrap());
        let secrets = Arc::new(MemorySecrets::default());
        let state = load(store.clone(), secrets.clone(), &server.url);
        let changes = Arc::new(AtomicUsize::new(0));
        let counter = changes.clone();
        state.on_change(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        Fixture { state, server, secrets, store, changes }
    }

    async fn signed_in() -> Fixture {
        let f = fixture().await;
        f.server.answer(200, json!({ "session_token": "tok-1", "account": account_json(false) }));
        f.state.email_verify("a@example.com", "123456").await.unwrap();
        f
    }

    #[tokio::test]
    async fn signing_in_keeps_the_token_in_the_keychain_and_survives_a_restart() {
        let f = signed_in().await;
        assert!(f.state.signed_in());
        assert_eq!(f.secrets.get(SESSION_ACCOUNT).as_deref(), Some("tok-1"));
        assert_eq!(f.changes.load(Ordering::SeqCst), 1);
        let sent = f.server.requests.lock()[0].clone();
        assert!(sent.contains("\"platform\":\"macos\"") && sent.contains("\"code\":\"123456\""));
        let cached: Value = f.store.get_json(ACCOUNT_KEY).unwrap().unwrap();
        assert!(!cached.to_string().contains("tok-1"));

        let again = load(f.store.clone(), f.secrets.clone(), &f.server.url);
        assert!(again.signed_in());
        assert_eq!(again.device_id, f.state.device_id);
    }

    fn remote_style(guide: &str, updated_at: i64) -> Value {
        json!({ "style": { "guide": guide, "stats": { "messages": 80 }, "studied_at": 5_000, "updated_at": updated_at } })
    }

    #[tokio::test]
    async fn a_writing_style_goes_up_comes_down_and_is_forgotten_everywhere() {
        use crate::mystyle;
        use crate::settings::SettingsStore;
        let f = signed_in().await;
        let settings = SettingsStore::load(f.store.clone());

        // Written here: sent once, and not again until it changes.
        mystyle::edit_guide(&f.store, &settings, "Writes short, relaxed messages.").unwrap();
        f.server.answer(200, json!({ "style": null }));
        f.server.answer(200, remote_style("Writes short, relaxed messages.", 50));
        assert!(!mystyle::sync(&f.store, &settings, &f.state).await.unwrap());
        let put = f.server.requests.lock().last().unwrap().clone();
        assert!(put.starts_with("PUT /v1/me/style") && put.contains("Writes short, relaxed messages."), "{put}");
        f.server.answer(200, remote_style("Writes short, relaxed messages.", 50));
        assert!(!mystyle::sync(&f.store, &settings, &f.state).await.unwrap(), "nothing new on either side");
        assert!(!f.server.requests.lock().last().unwrap().starts_with("PUT"));

        // Another device wrote a newer one: it comes down.
        f.server.answer(200, remote_style("Writes in full sentences.", 90));
        assert!(mystyle::sync(&f.store, &settings, &f.state).await.unwrap());
        assert_eq!(mystyle::guide(&settings.get()).as_deref(), Some("Writes in full sentences."));
        assert_eq!(mystyle::profile(&f.store).unwrap().unwrap().stats.messages, 80);

        // Forgotten here: the account's copy is deleted before anything is read back.
        mystyle::forget(&f.store, &settings).unwrap();
        f.server.answer(200, json!({ "style": null }));
        f.server.answer(200, json!({ "style": null }));
        mystyle::sync(&f.store, &settings, &f.state).await.unwrap();
        let sent = f.server.requests.lock().clone();
        assert!(sent[sent.len() - 2].starts_with("DELETE /v1/me/style"), "{sent:?}");
        assert_eq!(mystyle::guide(&settings.get()), None);

        // Cleared by hand here (the guide edited to nothing): it is removed from the account too.
        mystyle::edit_guide(&f.store, &settings, "Writes in full sentences.").unwrap();
        mystyle::edit_guide(&f.store, &settings, "").unwrap();
        f.server.answer(200, remote_style("Writes in full sentences.", 120));
        f.server.answer(200, json!({ "style": null }));
        assert!(!mystyle::sync(&f.store, &settings, &f.state).await.unwrap());
        assert!(f.server.requests.lock().last().unwrap().starts_with("DELETE /v1/me/style"));

        // Forgotten on another device: this one lets go of its guide too.
        f.server.answer(200, remote_style("Writes in full sentences.", 120));
        assert!(mystyle::sync(&f.store, &settings, &f.state).await.unwrap());
        f.server.answer(200, json!({ "style": null }));
        assert!(mystyle::sync(&f.store, &settings, &f.state).await.unwrap());
        assert_eq!(mystyle::guide(&settings.get()), None);
    }

    #[tokio::test]
    async fn a_wrong_code_is_reported_and_signs_nobody_in() {
        let f = fixture().await;
        f.server.answer(400, json!({ "error": { "message": "That code is wrong or has expired." } }));
        let error = f.state.email_verify("a@example.com", "000000").await.unwrap_err();
        assert_eq!(error, AccountError::Rejected("That code is wrong or has expired.".into()));
        assert!(!f.state.signed_in());
    }

    #[tokio::test]
    async fn only_a_401_signs_out() {
        let f = signed_in().await;
        for status in [500, 502, 503, 429, 404] {
            f.server.answer(status, json!({}));
            assert!(f.state.refresh().await.is_err());
            assert!(f.state.signed_in(), "{status}");
        }
        f.store.set_json("history-stand-in", &"kept").unwrap();
        f.server.answer(401, json!({ "error": { "message": "no" } }));
        assert_eq!(f.state.refresh().await.unwrap_err(), AccountError::SignedOut);
        assert!(!f.state.signed_in());
        assert_eq!(f.secrets.get(SESSION_ACCOUNT), None);
        assert_eq!(f.store.get_json::<String>("history-stand-in").unwrap().as_deref(), Some("kept"));
        assert!(!load(f.store.clone(), f.secrets.clone(), &f.server.url).signed_in());
    }

    #[tokio::test]
    async fn offline_stays_signed_in_and_sign_out_still_works() {
        let f = signed_in().await;
        let offline = load(f.store.clone(), f.secrets.clone(), "http://127.0.0.1:9");
        assert_eq!(offline.refresh().await.unwrap_err(), AccountError::Unreachable);
        assert!(offline.signed_in());
        assert_eq!(offline.delete().await.unwrap_err(), AccountError::Unreachable);
        assert!(offline.signed_in(), "an account that wasn't deleted stays signed in");
        offline.sign_out().await;
        assert!(!offline.signed_in());
    }

    #[tokio::test]
    async fn a_redirect_is_not_followed() {
        let f = signed_in().await;
        f.server.answer(302, json!({}));
        assert!(f.state.refresh().await.is_err());
        assert_eq!(f.server.requests.lock().len(), 2);
        assert!(f.state.signed_in());
    }

    #[tokio::test]
    async fn a_late_answer_for_an_old_session_is_ignored() {
        let f = signed_in().await;
        let old = f.state.generation.load(Ordering::SeqCst);
        f.server.answer(200, json!({ "session_token": "tok-2", "account": account_json(true) }));
        f.state.email_verify("a@example.com", "123456").await.unwrap();
        f.state.forget(Some(old));
        assert!(f.state.signed_in());
        assert!(f.state.keep(account_json(false), old).is_err());
        assert!(f.state.account().unwrap().prefs.news);
    }

    #[tokio::test]
    async fn settings_changes_are_sent_with_the_token_and_cached() {
        let f = signed_in().await;
        f.server.answer(200, account_json(true));
        assert!(f.state.set_news(true).await.unwrap().prefs.news);
        let sent = f.server.requests.lock().last().unwrap().clone();
        assert!(sent.starts_with("PUT /v1/me/email-prefs") && sent.to_lowercase().contains("authorization: bearer tok-1"));
        assert!(f.state.sign_out_device("../me").await.is_err());
        assert_eq!(f.server.requests.lock().len(), 2);
    }
}
