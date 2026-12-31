//! Hams: hold a key, speak, and polished text appears wherever you're typing.

mod accounts;
mod audio;
#[cfg(test)]
mod bindings;
mod commands;
mod google;
mod import_v1;
mod logging;
mod overlay;
mod platform;
mod secrets;
mod sounds;
mod state;
mod ui;
mod updater;

// The engine lives in hams-core (shared with the mobile apps); re-exported so
// desktop code keeps using `crate::controller`, `crate::settings` and so on.
pub(crate) use hams_core::{notes, account, cloud_usage, controller, error, input, insights, llm, mystyle, paths, rewrite, rules, settings, store, stt, text};

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
#[cfg(target_os = "macos")]
use tauri::RunEvent;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use controller::{Controller, Deps, Input};
use input::{HotkeyAction, Matcher};
use settings::{SecretCache, SettingsStore};
use state::AppState;
use store::Store;
use stt::Transcriber;

static LOG_GUARD: OnceLock<tracing_appender::non_blocking::WorkerGuard> = OnceLock::new();

fn open_store() -> Arc<Store> {
    let path = paths::database_path();
    match Store::open(&path) {
        Ok(store) => Arc::new(store),
        Err(error) => {
            tracing::error!("Could not open {}: {error}. Using a temporary database.", path.display());
            Arc::new(Store::open_in_memory().expect("in-memory database"))
        }
    }
}

#[cfg(feature = "local-stt")]
fn transcriber() -> Arc<dyn Transcriber> {
    Arc::new(stt::WhisperEngine::new())
}

#[cfg(not(feature = "local-stt"))]
fn transcriber() -> Arc<dyn Transcriber> {
    struct Unavailable;
    impl Transcriber for Unavailable {
        fn transcribe(&self, _: &[f32], _: &stt::SttRequest) -> error::AppResult<String> {
            Err(error::AppError::Transcription("this build has no local speech engine".into()))
        }
    }
    Arc::new(Unavailable)
}

/// Launched by "Open at login": start quietly in the menu bar.
const HIDDEN_ARG: &str = "--hidden";

pub(crate) fn show_main(app: &AppHandle) {
    // The Dock icon is only shown while the window is open; otherwise Hams lives in the menu bar.
    #[cfg(target_os = "macos")]
    let _ = app.set_dock_visibility(true);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let store = open_store();
    let settings = Arc::new(SettingsStore::load(Arc::clone(&store)));
    let secrets = Arc::new(SecretCache::new(Arc::new(secrets::KeychainSecrets)));
    import_v1::run(&store, &settings, &secrets);
    let current = settings.get();

    overlay::create(&handle);
    let ui = Arc::new(ui::TauriUi::new(handle.clone(), Arc::clone(&settings)));
    let speech = Arc::new(stt::Routed::new(transcriber(), Arc::clone(&settings), Arc::clone(&secrets)));
    let stt: Arc<dyn Transcriber> = speech.clone();
    let recording = Arc::new(AtomicBool::new(false));
    let account = accounts::start(&handle, Arc::clone(&store), Arc::clone(&secrets))?;

    let deps = Deps {
        recorder: audio::new_recorder(),
        stt: Arc::clone(&stt),
        desktop: Arc::new(platform::NativeDesktop),
        polisher: {
            let secrets = Arc::clone(&secrets);
            Arc::new(move |settings| state::make_polisher(&secrets, settings))
        },
        ui: ui.clone(),
        store: Arc::clone(&store),
        settings: Arc::clone(&settings),
        access: account.clone(),
        voices: Arc::new(hams_core::voices::Installed),
        recording: Arc::clone(&recording),
        own_pid: std::process::id() as i64,
    };
    let controller = tauri::async_runtime::block_on(async { Controller::spawn(deps) });

    // Keyboard shortcuts → controller.
    let matcher = Arc::new(Mutex::new(Matcher::new(state::bindings(&current))));
    let (hotkey_tx, mut hotkey_rx) = tokio::sync::mpsc::unbounded_channel();
    let hotkey_error = match platform::start_hotkeys(Arc::clone(&matcher), Arc::clone(&recording), hotkey_tx.clone()) {
        Ok(()) => None,
        Err(error) => {
            tracing::error!("{error}");
            Some(error.to_string())
        }
    };
    {
        let (controller, app) = (controller.clone(), handle.clone());
        tauri::async_runtime::spawn(async move {
            while let Some(action) = hotkey_rx.recv().await {
                // The shortcut recorder talks to the window, not the controller.
                let _ = match action {
                    HotkeyAction::Captured(shortcut) => app.emit_to("main", "shortcut-captured", Some(shortcut.to_string())),
                    HotkeyAction::CaptureCancelled => app.emit_to("main", "shortcut-captured", None::<String>),
                    HotkeyAction::Probe(down) => app.emit_to("main", "shortcut-probe", down),
                    action => {
                        controller.send(Input::Hotkey(action));
                        Ok(())
                    }
                };
            }
        });
    }

    let state = AppState {
        controller,
        store,
        settings,
        ui,
        matcher,
        hotkey_error: Mutex::new(hotkey_error),
        recording,
        hotkey_tx,
        downloads: Default::default(),
        stt,
        speech,
        secrets,
        account: Arc::clone(&account),
    };
    state.warm_up(&current.model);
    app.manage(state);
    app.manage(accounts::GoogleWait::default());
    app.manage(updater::Updates::default());
    updater::spawn_checks(handle.clone());
    // Hams stays open for weeks, so the "keep History for N days" choice is applied daily too
    // (it also runs when Hams starts and when the choice is saved).
    {
        let (settings, app) = (Arc::clone(&app.state::<AppState>().settings), handle.clone());
        tauri::async_runtime::spawn(async move {
            let mut every_day = tokio::time::interval(std::time::Duration::from_secs(24 * 60 * 60));
            every_day.tick().await; // the first tick is immediate and startup already did it
            loop {
                every_day.tick().await;
                let settings = Arc::clone(&settings);
                let _ = tauri::async_runtime::spawn_blocking(move || settings.apply_retention()).await;
                let _ = app.emit("data-changed", ());
            }
        });
    }

    // Anonymous usage counts, only if they said yes.
    {
        let state = app.state::<AppState>();
        hams_core::analytics::set_app_version(&app.package_info().version.to_string());
        let settings = state.settings.get();
        hams_core::analytics::track(&settings, &state.store, hams_core::analytics::Event::app_started(&settings));
    }

    // The writing style (My style) follows the person between devices: a minute after start, then
    // every few hours, send what changed here and take what changed elsewhere.
    {
        let (store, settings, account) = {
            let state = app.state::<AppState>();
            (Arc::clone(&state.store), Arc::clone(&state.settings), Arc::clone(&state.account))
        };
        let app = handle.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            loop {
                match mystyle::sync(&store, &settings, &account).await {
                    Ok(true) => {
                        let _ = app.emit("data-changed", ());
                    }
                    Ok(false) => {}
                    Err(error) => tracing::debug!("My style sync: {error}"),
                }
                tokio::time::sleep(std::time::Duration::from_secs(6 * 60 * 60)).await;
            }
        });
    }

    // Menu-bar / tray menu.
    let show = MenuItem::with_id(app, "show", "Open Hams", true, None::<&str>)?;
    let paste = MenuItem::with_id(app, "paste_last", "Paste Last Dictation", true, None::<&str>)?;
    let note = MenuItem::with_id(app, "note", "Start or Finish a Note", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Hams", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &note, &paste, &separator, &quit])?;
    let mut tray = TrayIconBuilder::with_id("hams").menu(&menu).tooltip("Hams");
    #[cfg(target_os = "macos")]
    {
        // Monochrome template image: macOS tints it to match the menu bar.
        let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray/tray-template@2x.png"))?;
        tray = tray.icon(icon).icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, event| match event.id.as_ref() {
        "show" => show_main(app),
        "paste_last" => app.state::<AppState>().controller.send(Input::PasteLast),
        "note" => app.state::<AppState>().controller.send(Input::Note(None)),
        "quit" => app.exit(0),
        _ => {}
    })
    .build(app)?;

    let launched_at_login = std::env::args().any(|a| a == HIDDEN_ARG);
    if !launched_at_login || !current.onboarding_done || account.account().is_none() {
        show_main(&handle);
    } else {
        #[cfg(target_os = "macos")]
        let _ = handle.set_dock_visibility(false);
    }
    Ok(())
}

pub fn run() {
    let _ = LOG_GUARD.set(logging::init());
    tracing::info!("Hams {} starting", env!("CARGO_PKG_VERSION"));

    let app = tauri::Builder::default()
        // Must be first: a second launch just brings the running Hams forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(setup)
        .on_window_event(|window, event| {
            // Closing the main window keeps Hams running in the menu bar.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                    #[cfg(target_os = "macos")]
                    let _ = window.app_handle().set_dock_visibility(false);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            accounts::account_status,
            accounts::account_email_start,
            accounts::account_email_verify,
            accounts::account_google,
            accounts::account_google_cancel,
            accounts::account_refresh,
            accounts::account_set_name,
            accounts::account_set_news,
            accounts::account_sign_out_device,
            accounts::account_sign_out,
            accounts::account_delete,
            commands::get_settings,
            commands::save_settings,
            commands::shortcut_capture_start,
            commands::shortcut_probe_start,
            commands::shortcut_capture_stop,
            commands::set_api_key,
            commands::get_status,
            commands::dictation_toggle,
            commands::dictation_stop,
            commands::note_toggle,
            commands::notes,
            commands::note_rename,
            commands::note_delete,
            commands::note_rename_speaker,
            commands::voices_status,
            commands::download_voices,
            commands::note_options,
            commands::system_audio_available,
            commands::note_set_project,
            commands::note_summarize,
            commands::projects,
            commands::project_add,
            commands::project_rename,
            commands::project_delete,
            commands::dictation_cancel,
            commands::dictation_undo,
            commands::list_microphones,
            commands::list_models,
            commands::download_model,
            commands::cancel_model_download,
            commands::delete_model,
            commands::history,
            commands::history_recent,
            commands::history_update,
            commands::history_restyle,
            commands::style_try,
            commands::rewrite_pasted,
            commands::writing_samples,
            commands::set_writing_samples,
            commands::history_pin,
            commands::history_delete,
            commands::history_clear,
            commands::stats,
            commands::weekly_wrap,
            commands::setup_step,
            commands::dictionary,
            commands::dictionary_upsert,
            commands::dictionary_delete,
            commands::suggestions,
            commands::suggestion_resolve,
            commands::snippets,
            commands::snippet_upsert,
            commands::snippet_delete,
            commands::copy_text,
            commands::permissions,
            commands::request_accessibility,
            commands::request_microphone,
            commands::retry_hotkeys,
            commands::restart_app,
            commands::diagnostic_report,
            commands::open_logs_folder,
            commands::export_data,
            commands::erase_everything,
            commands::report_problem,
            commands::open_permission_settings,
            commands::rules_version,
            commands::styles,
            commands::my_style,
            commands::cloud_usage,
            commands::cloud_usage_reset,
            commands::study_style,
            commands::use_hams_for_style,
            commands::edit_style_guide,
            commands::forget_style,
            commands::recent_apps,
            commands::default_ai_model,
            commands::test_ai,
            commands::set_speech_token,
            commands::speech_status,
            commands::test_speech_server,
            commands::ollama_models,
            commands::autostart_enabled,
            commands::set_autostart,
            commands::app_version,
            commands::update_check,
            commands::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build Hams");

    app.run(|app, event| {
        // A click on the Dock icon; only macOS has it.
        #[cfg(target_os = "macos")]
        if let RunEvent::Reopen { .. } = event {
            show_main(app);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (app, event);
    });
}
