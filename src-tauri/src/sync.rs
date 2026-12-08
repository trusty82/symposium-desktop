//! Surveillance du fichier de l'addon : à chaque nouvel export (déconnexion ou
//! /reload en jeu), il est envoyé au site.

use crate::{api, savedvars, settings::{Settings, SyncReport}};
use std::{path::{Path, PathBuf}, sync::{Arc, Mutex}, thread, time::{Duration, SystemTime, UNIX_EPOCH}};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

pub type Shared = Arc<Mutex<Settings>>;

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Envoie le dernier export s'il est nouveau (ou toujours, si `force`). Renvoie le compte rendu, s'il y a eu envoi.
pub fn sync_once(app: &AppHandle, state: &Shared, config_dir: &Path, force: bool) -> Option<SyncReport> {
    let settings = state.lock().unwrap().clone();
    if !settings.ready() { return None; }

    let report = match savedvars::read_last_export(Path::new(&settings.saved_variables)) {
        Err(message) => SyncReport { at: now(), ok: false, message, character: None, url: None, export_at: None },
        Ok(None) => {
            if !force { return None; }
            SyncReport { at: now(), ok: false, message: "Pas encore d’export dans ce fichier : tape /symposium en jeu, puis déconnecte-toi ou fais /reload.".into(), character: None, url: None, export_at: None }
        }
        Ok(Some(export)) if settings.last_export_at == Some(export.at) => {
            if !force { return None; }
            // Renvoyer le même export ne changerait rien à la fiche : on l'explique plutôt.
            SyncReport {
                at: now(), ok: false,
                message: "C’est le même export qu’au dernier envoi : ta fiche est déjà à jour avec. Pour envoyer ton équipement actuel, tape /symposium en jeu puis /reload.".into(),
                character: None, url: settings.last_sync.as_ref().and_then(|r| r.url.clone()), export_at: Some(export.at),
            }
        }
        Ok(Some(export)) => match api::upload(&settings.site_url, &settings.token, &export.code) {
            Ok(done) => {
                state.lock().unwrap().last_export_at = Some(export.at);
                SyncReport {
                    at: now(), ok: true,
                    message: format!("Fiche de {} {} sur le site.", done.name, if done.created { "créée" } else { "mise à jour" }),
                    character: Some(done.name), url: Some(done.url), export_at: Some(export.at),
                }
            }
            Err(message) => SyncReport { at: now(), ok: false, message, character: None, url: None, export_at: Some(export.at) },
        },
    };

    {
        let mut s = state.lock().unwrap();
        s.last_sync = Some(report.clone());
        let _ = s.save(config_dir);
    }
    let _ = app.emit("sync", &report);
    let _ = app.notification().builder().title("Symposium").body(&report.message).show();
    Some(report)
}

/// Empreinte d'une fin de raid (pour ne l'envoyer qu'une fois ; le site écarte aussi les doublons).
fn fingerprint(code: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    code.hash(&mut h);
    format!("{:016x}-{}", h.finish(), code.len())
}

/// Envoie au site les fins de raid de l'addon pas encore envoyées : le Conseil les valide sur la page EPGP.
pub fn sync_raids(app: &AppHandle, state: &Shared, config_dir: &Path) {
    let settings = state.lock().unwrap().clone();
    if !settings.ready() { return; }
    for code in savedvars::read_raid_exports(Path::new(&settings.saved_variables)) {
        let print = fingerprint(&code);
        if settings.sent_raids.contains(&print) { continue; }
        let message = match api::upload_raid(&settings.site_url, &settings.token, &code) {
            Ok(done) => done.new.then(|| "Fin de raid envoyée au site : le Conseil la validera sur la page EPGP.".to_string()),
            // Pas joignable : on réessaiera au prochain passage.
            Err((_, false)) => return,
            Err((message, true)) => Some(format!("Fin de raid refusée par le site : {message}")),
        };
        {
            let mut s = state.lock().unwrap();
            s.sent_raids.push(print);
            let excess = s.sent_raids.len().saturating_sub(30);
            s.sent_raids.drain(..excess);
            let _ = s.save(config_dir);
        }
        if let Some(message) = message {
            let _ = app.notification().builder().title("Symposium").body(&message).show();
        }
    }
}

/// Vérifie le fichier toutes les 5 secondes : il ne change qu'à la déconnexion ou au /reload.
pub fn watch(app: AppHandle, state: Shared, config_dir: PathBuf) {
    thread::spawn(move || {
        let mut last_seen: Option<(String, SystemTime)> = None;
        loop {
            let path = state.lock().unwrap().saved_variables.clone();
            if let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) {
                let changed = last_seen.as_ref().map_or(true, |(p, t)| p != &path || *t != modified);
                if changed {
                    last_seen = Some((path, modified));
                    sync_once(&app, &state, &config_dir, false);
                    sync_raids(&app, &state, &config_dir);
                }
            }
            thread::sleep(Duration::from_secs(5));
        }
    });
}
