//! Transcripción a Word: the desktop shell. Everything runs on this computer except fetching the
//! YouTube captions and the one-time model download.

pub mod pipeline;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use pipeline::{job, models, paths, settings::{Recent, Settings}, Cancel};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Default)]
struct AppState {
    job: Mutex<Option<Cancel>>,
    download: Mutex<Option<Cancel>>,
}

type CmdResult<T> = Result<T, String>;

#[derive(Serialize)]
struct AppInfo {
    version: String,
    logical_cpus: u32,
    default_output_dir: String,
}

#[tauri::command]
fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        logical_cpus: std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4),
        default_output_dir: paths::default_output_dir().to_string_lossy().into_owned(),
    }
}

#[tauri::command]
fn models_status() -> models::Status {
    models::status(&paths::models_dir())
}

#[tauri::command]
async fn download_models(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    let cancel = Cancel::default();
    *state.download.lock().unwrap() = Some(cancel.clone());
    let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
    let result = models::download(&paths::models_dir(), &cancel, &mut |done, total| {
        // ~5 updates a second is plenty for a progress bar
        if last.elapsed().as_millis() >= 200 || done == total {
            last = std::time::Instant::now();
            let _ = app.emit("download://progress", (done, total));
        }
    })
    .await;
    *state.download.lock().unwrap() = None;
    result.map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_download(state: State<'_, AppState>) {
    if let Some(c) = state.download.lock().unwrap().as_ref() {
        c.store(true, Ordering::Relaxed);
    }
}

fn llama_exe(app: &AppHandle) -> PathBuf {
    if let Ok(p) = std::env::var("T2W_LLAMA") {
        return p.into();
    }
    let name = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    app.path().resource_dir().map(|d| d.join("llama").join(name)).unwrap_or_else(|_| name.into())
}

#[tauri::command]
async fn start_job(app: AppHandle, state: State<'_, AppState>, url: String) -> CmdResult<job::Done> {
    let cancel = Cancel::default();
    {
        let mut slot = state.job.lock().unwrap();
        if slot.is_some() {
            return Err("Ya hay un documento en proceso.".into());
        }
        *slot = Some(cancel.clone());
    }
    let settings = Settings::load();
    let p = job::Paths {
        models: paths::models_dir(),
        llama_exe: llama_exe(&app),
        log_dir: Some(paths::data_dir().join("logs")),
    };
    let emitter = app.clone();
    let on: job::OnProgress = std::sync::Arc::new(move |p| {
        let _ = emitter.emit("job://progress", p);
    });
    let result = job::run(&url, settings.threads, settings.output_dir(), &p, cancel, on).await;
    *state.job.lock().unwrap() = None;
    let done = result.map_err(|e| e.to_string())?;

    let mut s = Settings::load();
    s.add_recent(Recent {
        title: done.title.clone(),
        path: done.path.clone(),
        url: url.trim().to_string(),
        created: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
    });
    let _ = s.save();
    Ok(done)
}

#[tauri::command]
fn cancel_job(state: State<'_, AppState>) {
    if let Some(c) = state.job.lock().unwrap().as_ref() {
        c.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

/// Saves threads + output folder; the recent list is owned by the backend.
#[tauri::command]
fn save_settings(settings: Settings) -> CmdResult<Settings> {
    let mut s = Settings::load();
    s.threads = settings.threads;
    s.output_dir = settings.output_dir;
    s.save().map_err(|e| e.to_string())?;
    Ok(s)
}

#[tauri::command]
fn open_document(app: AppHandle, path: String) -> CmdResult<()> {
    if !std::path::Path::new(&path).exists() {
        return Err("Ese documento ya no está en su lugar (¿se movió o se borró?).".into());
    }
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn show_in_folder(app: AppHandle, path: String) -> CmdResult<()> {
    let p = PathBuf::from(&path);
    if p.is_dir() {
        return app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string());
    }
    app.opener().reveal_item_in_dir(p).map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            app_info,
            models_status,
            download_models,
            cancel_download,
            start_job,
            cancel_job,
            get_settings,
            save_settings,
            open_document,
            show_in_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
