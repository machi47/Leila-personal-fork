mod config;
mod diagnostics;
mod download;
mod engine;
mod evidence;
mod fork_profile;
mod game_settings;
mod launch;
mod launch_log;
mod prereqs;
mod runtime_control;
mod system;
mod update;

use config::{Config, Graphics, Options, GAME_EXE};
use launch::Shared;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Manager, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct View {
    config: Config,
    engine_bundled: bool,
    engine_ready: bool,
    engine_version: Option<String>,
    shaders_ready: bool,
    managed_performance: bool,
    dlss_ready: bool,
    busy: bool,
    settings_found: bool,
    app_version: &'static str,
}

fn view(shared: &Shared) -> View {
    let mut config = Config::load();
    let managed = system::personal_target(specs());
    fork_profile::manage_engine(&mut config.options, managed);
    let translator = engine::translator();
    let driver = system::pipeline_driver_key(specs());
    let starter = translator.as_deref().and_then(|t| launch::starter_mark(&config, t));
    let shaders_ready = engine::ready(&config.install_dir) && fork_profile::preparation_ready(
        &config, translator.as_deref(), driver.as_deref(), starter.as_deref(),
    );
    View {
        engine_bundled: engine::bundled(),
        engine_ready: engine::ready(&config.install_dir),
        engine_version: engine::version().map(|v| v.chars().take(12).collect()),
        shaders_ready,
        managed_performance: managed,
        dlss_ready: download::streamline_ready(&launch::streamline_dir(&config)),
        busy: *shared.busy.lock().unwrap(),
        settings_found: !game_settings::files(&config.data_dir()).is_empty(),
        app_version: update::current(),
        config,
    }
}

fn specs() -> &'static system::Specs {
    static SPECS: OnceLock<system::Specs> = OnceLock::new();
    SPECS.get_or_init(system::specs)
}

fn report() -> system::Report {
    system::report(specs(), Config::load().logs_dir())
}

#[tauri::command]
fn state(shared: State<Arc<Shared>>) -> View {
    view(&shared)
}

#[tauri::command]
fn set_game_dir(path: String, shared: State<Arc<Shared>>) -> Result<View, String> {
    let busy = shared.busy.lock().unwrap();
    if *busy {
        return Err("Wait for the current run to finish before changing the game folder.".into());
    }
    let dir = PathBuf::from(path);
    if !dir.join(GAME_EXE).is_file() {
        return Err(format!("That folder does not have {GAME_EXE} in it. Pick the folder with the game files and the exe."));
    }
    let mut cfg = Config::load();
    cfg.game_dir = Some(dir);
    cfg.preloaded = None;
    cfg.preloaded_driver = None;
    cfg.starter_done = None;
    cfg.save()?;
    drop(busy);
    Ok(view(&shared))
}

#[tauri::command]
fn set_install_dir(path: String, shared: State<Arc<Shared>>) -> Result<View, String> {
    let busy = shared.busy.lock().unwrap();
    if *busy {
        return Err("Wait for the game to close first.".into());
    }
    let mut cfg = Config::load();
    let dir = PathBuf::from(path);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    cfg.install_dir = if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("leila")) { dir } else { dir.join("Leila") };
    cfg.preloaded = None;
    cfg.preloaded_driver = None;
    cfg.starter_done = None;
    cfg.save()?;
    drop(busy);
    Ok(view(&shared))
}

#[tauri::command]
fn save_options(options: Options, shared: State<Arc<Shared>>) -> Result<View, String> {
    // Serialize config load/save with folder changes and launch ownership. A run
    // saves shader receipts from its own snapshot, so concurrent option writes
    // would otherwise overwrite either those receipts or the user's choices.
    let busy = shared.busy.lock().unwrap_or_else(|e| e.into_inner());
    if *busy {
        return Err("Wait for the current run to finish before changing settings.".into());
    }
    let mut cfg = Config::load();
    cfg.options = options;
    fork_profile::manage_engine(&mut cfg.options, system::personal_target(specs()));
    cfg.save()?;
    game_settings::apply(&cfg.data_dir(), &cfg.options)
        .map_err(|error| format!("Launcher settings were saved, but the game settings file could not be updated: {error}"))?;
    drop(busy);
    Ok(view(&shared))
}

#[tauri::command]
fn preset(name: String) -> Graphics {
    Graphics::preset(&name)
}

fn suited(mut o: Options) -> Options {
    if system::personal_target(specs()) {
        return fork_profile::apply(o);
    }
    let e = report().estimate;
    o.preset = e.preset.clone();
    o.graphics = Graphics::preset(&e.preset);
    o.console = e.console.clone();
    o.dlss = e.dlss.clone();
    o
}

#[tauri::command]
fn recommended() -> Options {
    suited(Config::load().options)
}

fn first_start() {
    if Config::exists() {
        return;
    }
    let mut cfg = Config::default();
    cfg.options = suited(cfg.options);
    if let Err(error) = cfg.save() {
        eprintln!("Could not save initial launcher settings: {error}");
    }
}

#[tauri::command]
async fn system_report() -> system::Report {
    report()
}

#[tauri::command]
fn prerequisites() -> Vec<prereqs::Check> {
    prereqs::checks()
}

#[tauri::command]
async fn fix(id: String, app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || prereqs::fix(&app, &id)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn launch(app: AppHandle, shared: State<Arc<Shared>>) -> Result<(), String> {
    if *shared.busy.lock().unwrap() {
        return Err("Already running.".into());
    }
    let shared = shared.inner().clone();
    std::thread::spawn(move || launch::run(app, shared, true));
    Ok(())
}

#[tauri::command]
fn build_shaders(app: AppHandle, shared: State<Arc<Shared>>) -> Result<(), String> {
    if *shared.busy.lock().unwrap() {
        return Err("Already running.".into());
    }
    let shared = shared.inner().clone();
    std::thread::spawn(move || launch::run(app, shared, false));
    Ok(())
}

#[tauri::command]
fn stop(app: AppHandle, shared: State<Arc<Shared>>) -> Result<(), String> {
    launch::stop(&shared)?;
    if !*shared.busy.lock().unwrap_or_else(|e| e.into_inner()) {
        let shared = shared.inner().clone();
        tauri::async_runtime::spawn_blocking(move || launch::recover_diagnostics(&app, &shared));
    }
    Ok(())
}

#[tauri::command]
fn preload_again(shared: State<Arc<Shared>>) -> Result<View, String> {
    let busy = shared.busy.lock().unwrap_or_else(|e| e.into_inner());
    if *busy {
        return Err("Wait for the current run to finish before resetting shader preparation.".into());
    }
    let mut cfg = Config::load();
    cfg.preloaded = None;
    cfg.preloaded_driver = None;
    cfg.save()?;
    drop(busy);
    Ok(view(&shared))
}

#[tauri::command]
fn open_folder(which: String) -> Result<(), String> {
    let cfg = Config::load();
    let path = match which.as_str() {
        "logs" => cfg.logs_dir(),
        "build" => cfg.game_dir.clone().ok_or("No build added yet")?,
        _ => cfg.install_dir.clone(),
    };
    std::fs::create_dir_all(&path).ok();
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn diagnostics_state(shared: State<Arc<Shared>>) -> launch::DiagnosticsView {
    shared.diagnostics.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
fn show_diagnostics(shared: State<Arc<Shared>>) -> Result<(), String> {
    launch::show_diagnostics(&shared)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            first_start();
            let shared = Arc::new(Shared::default());
            app.manage(shared.clone());
            let app_handle = app.handle().clone();
            std::thread::spawn(move || {
                launch::recover_diagnostics(&app_handle, &shared);
                update::clean_up();
                specs();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            state,
            set_game_dir,
            set_install_dir,
            save_options,
            preset,
            recommended,
            system_report,
            prerequisites,
            fix,
            launch,
            build_shaders,
            stop,
            preload_again,
            open_folder,
            diagnostics_state,
            show_diagnostics
        ])
        .run(tauri::generate_context!())
        .expect("error while running Leila");
}
