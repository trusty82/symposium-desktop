//! Symposium : relie l'addon WoW: Forever au site symposium-gaming.com.
//! Surveille SavedVariables\Symposium.lua et envoie la fiche du personnage au
//! site à chaque déconnexion du jeu. Tourne dans la zone de notification.

mod addon;
mod api;
mod combatlog;
mod flavors;
mod place_nette;
mod savedvars;
mod settings;
mod sync;
mod update;

use settings::Settings;
use std::{path::PathBuf, sync::{Arc, Mutex}};
use sync::Shared;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State,
};
use tauri_plugin_autostart::MacosLauncher;

struct ConfigDir(PathBuf);

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn get_settings(state: State<'_, Shared>) -> Settings {
    state.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(token: String, saved_variables: String, site_url: Option<String>, update_addon: Option<bool>, beta_addon: Option<bool>, upload_combat_logs: Option<bool>, state: State<'_, Shared>, dir: State<'_, ConfigDir>) -> Result<Settings, String> {
    let mut s = state.lock().unwrap();
    if let Some(update) = update_addon { s.update_addon = update; }
    if let Some(beta) = beta_addon { s.beta_addon = beta; }
    if let Some(upload) = upload_combat_logs { s.upload_combat_logs = upload; }
    if s.saved_variables != savedvars::resolve(&saved_variables) { s.last_export_at = None; }
    s.token = token.trim().to_string();
    s.saved_variables = savedvars::resolve(&saved_variables);
    if let Some(site) = site_url.filter(|u| !u.trim().is_empty()) { s.site_url = settings::allowed_site(&site)?; }
    s.save(&dir.0)?;
    Ok(s.clone())
}

#[tauri::command]
fn detect_saved_variables() -> Vec<savedvars::Candidate> {
    savedvars::detect()
}

#[tauri::command]
async fn test_connection(token: String, site_url: Option<String>, state: State<'_, Shared>) -> Result<api::Me, String> {
    let site = match site_url.filter(|u| !u.trim().is_empty()) {
        Some(url) => settings::allowed_site(&url)?,
        None => state.lock().unwrap().site_url.clone(),
    };
    tauri::async_runtime::spawn_blocking(move || api::me(&site, &token)).await.map_err(|e| e.to_string())?
}

/// Nom de l'ordinateur, montré sur la page d'autorisation du site.
fn device_name() -> String {
    let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_default();
    let os = if cfg!(target_os = "windows") { "Windows" } else if cfg!(target_os = "macos") { "Mac" } else { "Linux" };
    if host.trim().is_empty() { format!("Ordinateur {os}") } else { format!("{} ({os})", host.trim()) }
}

/// « Se connecter avec le site » : demande un code et ouvre la page d'autorisation dans le navigateur.
#[tauri::command]
async fn pair_start(app: AppHandle, state: State<'_, Shared>) -> Result<api::PairStart, String> {
    let site = state.lock().unwrap().site_url.clone();
    let start = tauri::async_runtime::spawn_blocking(move || api::pair_start(&site, &device_name())).await.map_err(|e| e.to_string())??;
    use tauri_plugin_opener::OpenerExt;
    let _ = app.opener().open_url(&start.url, None::<&str>);
    Ok(start)
}

#[derive(serde::Serialize)]
struct PairOutcome {
    status: &'static str,
    name: Option<String>,
    settings: Option<Settings>,
}

/// Où en est le code. Autorisé : le jeton est enregistré, le fichier de l'addon choisi s'il ne
/// l'était pas, et l'addon installé ou mis à jour dans la foulée.
#[tauri::command]
async fn pair_poll(secret: String, app: AppHandle, state: State<'_, Shared>, dir: State<'_, ConfigDir>) -> Result<PairOutcome, String> {
    let site = state.lock().unwrap().site_url.clone();
    let result = tauri::async_runtime::spawn_blocking(move || api::pair_poll(&site, &secret)).await.map_err(|e| e.to_string())??;
    match result {
        api::Pairing::Pending => Ok(PairOutcome { status: "pending", name: None, settings: None }),
        api::Pairing::Expired => Ok(PairOutcome { status: "expired", name: None, settings: None }),
        api::Pairing::Approved { token, name } => {
            let settings = {
                let mut s = state.lock().unwrap();
                s.token = token;
                if s.saved_variables.trim().is_empty() {
                    if let Some(path) = savedvars::best() { s.saved_variables = path; }
                }
                s.save(&dir.0)?;
                s.clone()
            };
            let handle = app.clone();
            std::thread::spawn(move || {
                if let Err(e) = update::update_addon(&handle, false) { eprintln!("{e}"); }
                let _ = handle.emit("settings", ());
            });
            Ok(PairOutcome { status: "approved", name: Some(name), settings: Some(settings) })
        }
    }
}

/// Les personnages du compte, le préféré en tête (page Personnages).
#[tauri::command]
async fn my_characters(state: State<'_, Shared>) -> Result<Vec<api::MeCharacter>, String> {
    let settings = state.lock().unwrap().clone();
    if settings.token.trim().is_empty() {
        return Err("Renseigne d’abord ton jeton personnel (Liaison).".into());
    }
    tauri::async_runtime::spawn_blocking(move || api::me(&settings.site_url, &settings.token).map(|me| me.characters))
        .await
        .map_err(|e| e.to_string())?
}

/// Choisit le personnage préféré sur le site.
#[tauri::command]
async fn set_main_character(id: i64, state: State<'_, Shared>) -> Result<Vec<api::MeCharacter>, String> {
    let settings = state.lock().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || api::set_main(&settings.site_url, &settings.token, id).map(|c| c.characters))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn sync_now(app: AppHandle, state: State<'_, Shared>, dir: State<'_, ConfigDir>) -> Result<Option<settings::SyncReport>, String> {
    let (state, dir) = (state.inner().clone(), dir.0.clone());
    tauri::async_runtime::spawn_blocking(move || sync::sync_once(&app, &state, &dir, true)).await.map_err(|e| e.to_string())
}

/// Addon : dossier, version installée et version du site.
#[tauri::command]
async fn addon_status(state: State<'_, Shared>) -> Result<addon::AddonStatus, String> {
    let settings = state.lock().unwrap().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let latest = if settings.token.is_empty() { None } else { api::me(&settings.site_url, &settings.token).ok().and_then(|m| addon::latest(&settings, &m)) };
        addon::status(&settings, latest)
    })
    .await
    .map_err(|e| e.to_string())
}

/// Met l'addon à jour tout de suite (même si la mise à jour automatique est désactivée).
#[tauri::command]
async fn update_addon_now(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || update::update_addon(&app, true)).await.map_err(|e| e.to_string())?
}

/// Classement EPGP récupéré tout de suite et déposé pour l'addon (pris en compte au /reload).
#[tauri::command]
async fn refresh_standings(state: State<'_, Shared>) -> Result<String, String> {
    let settings = state.lock().unwrap().clone();
    if !settings.ready() {
        return Err("Renseigne d’abord ton jeton et le fichier de l’addon (Liaison).".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let path = std::path::Path::new(&settings.saved_variables);
        // L'addon témoin doit être là pour recevoir le classement.
        addon::sync_marker(path, true, settings.upload_combat_logs)?;
        let standings = api::standings(&settings.site_url, &settings.token)?;
        let changed = addon::write_standings(path, &standings.code)?;
        Ok(format!(
            "Classement EPGP récupéré ({} joueurs){}. Fais /reload en jeu pour le charger.",
            standings.members.len(),
            if changed { "" } else { ", identique au précédent" }
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Journaux de combat des 30 derniers jours, toutes versions du jeu confondues.
#[tauri::command]
fn recent_logs(state: State<'_, Shared>) -> Vec<combatlog::LogFile> {
    let saved_variables = state.lock().unwrap().saved_variables.clone();
    combatlog::recent_logs(std::path::Path::new(&saved_variables))
}

/// Envoie au site tous les combats de boss d'un journal déjà écrit (un soir où l'envoi n'a pas eu lieu).
#[tauri::command]
async fn send_log(path: String, state: State<'_, Shared>) -> Result<String, String> {
    let settings = state.lock().unwrap().clone();
    if !settings.ready() {
        return Err("Renseigne d’abord ton jeton et le fichier de l’addon (Liaison).".into());
    }
    // Seulement un journal de combat du jeu, pas n'importe quel fichier.
    if !combatlog::recent_logs(std::path::Path::new(&settings.saved_variables)).iter().any(|l| l.path == path) {
        return Err("Journal introuvable : actualise la liste.".into());
    }
    tauri::async_runtime::spawn_blocking(move || combatlog::send_file(&settings.site_url, &settings.token, std::path::Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}

/// Version du Microsoft Store (MSIX) : pas de mise à jour ni de démarrage avec Windows réglés par l'application.
#[tauri::command]
fn store_build() -> bool {
    cfg!(feature = "store")
}

/// Recherche une mise à jour tout de suite ; l'installe s'il y en a une.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    update::check_and_install(&app).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Une seule instance : la relancer rouvre la fenêtre.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            // Place nette : la version installée se désinstalle (pas en développement).
            if !cfg!(debug_assertions) {
                place_nette::run(app.handle());
            }
            let dir = app.path().app_config_dir()?;
            let state: Shared = Arc::new(Mutex::new(Settings::load(&dir)));
            app.manage(state.clone());
            app.manage(ConfigDir(dir.clone()));

            // Zone de notification : ouvrir, envoyer maintenant, quitter.
            let open = MenuItem::with_id(app, "open", "Ouvrir Symposium", true, None::<&str>)?;
            let send = MenuItem::with_id(app, "sync", "Envoyer ma fiche maintenant", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &send, &quit])?;
            let (tray_state, tray_dir) = (state.clone(), dir.clone());
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Symposium")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "open" => show(app),
                    "sync" => {
                        let (app, state, dir) = (app.clone(), tray_state.clone(), tray_dir.clone());
                        std::thread::spawn(move || { sync::sync_once(&app, &state, &dir, true); });
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show(tray.app_handle());
                    }
                })
                .build(app)?;

            // Lancé avec Windows : discret, dans la zone de notification. Sinon, la fenêtre s'ouvre.
            if !std::env::args().any(|a| a == "--minimized") {
                show(app.handle());
            }

            sync::watch(app.handle().clone(), state.clone(), dir.clone());
            combatlog::watch(app.handle().clone(), state, dir);
            update::watch(app.handle().clone());
            Ok(())
        })
        // Fermer la fenêtre la cache : la surveillance continue.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![get_settings, save_settings, detect_saved_variables, test_connection, sync_now, check_update, addon_status, update_addon_now, refresh_standings, recent_logs, send_log, store_build, my_characters, set_main_character, pair_start, pair_poll])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Symposium");
}
