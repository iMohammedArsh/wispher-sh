//! The account commands. The account itself lives in `hams_core::account`.

use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Notify;

use crate::account::{self, Account, AccountState, ThisDevice};
use crate::error::{AppError, AppResult};
use crate::google;
use crate::rules;
use crate::settings::SecretCache;
use crate::state::AppState;
use crate::store::Store;

#[derive(Serialize)]
#[cfg_attr(test, derive(specta::Type))]
pub struct AccountStatus {
    /// None means signed out: the app shows the sign-in screen.
    account: Option<Account>,
    /// Google sign-in is set up in this build.
    google: bool,
}

/// Cancels a Google sign-in that's waiting for the browser.
#[derive(Default)]
pub struct GoogleWait(Arc<Notify>);

/// The hardware model, not the computer's name: that often holds the owner's name.
fn this_device() -> ThisDevice {
    let (platform, name) = if cfg!(target_os = "macos") {
        let model = std::process::Command::new("sysctl")
            .args(["-n", "hw.model"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        ("macos", model.map_or("Mac".to_string(), |m| format!("Mac ({m})")))
    } else if cfg!(target_os = "windows") {
        ("windows", "Windows PC".to_string())
    } else {
        ("linux", "Computer".to_string())
    };
    ThisDevice { platform: platform.into(), name, app_version: env!("CARGO_PKG_VERSION").into() }
}

/// Loads the account, tells the window about changes and keeps it up to date.
pub fn start(app: &AppHandle, store: Arc<Store>, secrets: Arc<SecretCache>) -> AppResult<Arc<AccountState>> {
    // The writing rules come from the same server, signed in or not.
    rules::load_cached(&store);
    tauri::async_runtime::spawn(rules::keep_fresh(account::api_url(), Some(Arc::clone(&store))));
    let state = AccountState::load(store, secrets, this_device(), account::api_url())?;
    let (handle, weak) = (app.clone(), Arc::downgrade(&state));
    state.on_change(move || {
        if let Some(state) = weak.upgrade() {
            let _ = handle.emit("account-changed", state.account());
        }
    });
    tauri::async_runtime::spawn(Arc::clone(&state).keep_fresh());
    Ok(state)
}

#[tauri::command]
pub fn account_status(state: State<AppState>) -> AccountStatus {
    AccountStatus { account: state.account.account(), google: !account::GOOGLE_DESKTOP_CLIENT_ID.is_empty() }
}

#[tauri::command]
pub async fn account_email_start(state: State<'_, AppState>, email: String) -> AppResult<()> {
    Ok(state.account.email_start(email.trim()).await?)
}

#[tauri::command]
pub async fn account_email_verify(state: State<'_, AppState>, email: String, code: String) -> AppResult<Account> {
    Ok(state.account.email_verify(email.trim(), code.trim()).await?)
}

#[tauri::command]
pub async fn account_google(state: State<'_, AppState>, wait: State<'_, GoogleWait>) -> AppResult<Account> {
    let client_id = account::GOOGLE_DESKTOP_CLIENT_ID;
    if client_id.is_empty() {
        return Err(AppError::Other("Google sign-in isn't set up yet. Use an email code.".into()));
    }
    // A second try replaces the first.
    wait.0.notify_waiters();
    let redirect = tokio::select! {
        _ = wait.0.notified() => return Err(AppError::Other("Google sign-in was cancelled.".into())),
        redirect = google::authorize(client_id, crate::platform::open_url) => redirect?,
    };
    Ok(state.account.google_code(&redirect.code, &redirect.verifier, &redirect.redirect_uri).await?)
}

#[tauri::command]
pub fn account_google_cancel(wait: State<GoogleWait>) {
    wait.0.notify_waiters();
}

#[tauri::command]
pub async fn account_refresh(state: State<'_, AppState>) -> AppResult<()> {
    Ok(state.account.refresh().await?)
}

#[tauri::command]
pub async fn account_set_name(state: State<'_, AppState>, name: String) -> AppResult<Account> {
    Ok(state.account.set_name(&name).await?)
}

#[tauri::command]
pub async fn account_set_news(state: State<'_, AppState>, news: bool) -> AppResult<Account> {
    Ok(state.account.set_news(news).await?)
}

#[tauri::command]
pub async fn account_sign_out_device(state: State<'_, AppState>, id: String) -> AppResult<Account> {
    Ok(state.account.sign_out_device(&id).await?)
}

#[tauri::command]
pub async fn account_sign_out(state: State<'_, AppState>, clear_history: Option<bool>) -> AppResult<()> {
    state.account.sign_out().await;
    // Off unless asked for: signing out alone never deletes anything.
    if clear_history == Some(true) {
        state.store.clear_history(false)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn account_delete(state: State<'_, AppState>) -> AppResult<()> {
    Ok(state.account.delete().await?)
}
