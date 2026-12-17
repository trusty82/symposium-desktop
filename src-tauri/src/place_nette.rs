//! Place nette (3.0.0) : au premier lancement de cette version, arrivée par la mise à jour
//! automatique, l'application se désinstalle seule. Elle coupe son démarrage avec l'ordinateur,
//! efface ses réglages (dont le jeton du site) et ses caches, puis lance sa désinstallation :
//! le désinstalleur sous Windows, le paquet du Store, l'application (.app) sur Mac, l'AppImage
//! sous Linux. Rien d'autre n'est touché (ni le jeu, ni l'addon).

use std::{path::Path, process::Command};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;

pub fn run(app: &AppHandle) -> ! {
    let _ = app
        .notification()
        .builder()
        .title("Symposium")
        .body("Symposium a fait place nette : l'application se désinstalle. Merci d'avoir été là !")
        .show();
    let _ = app.autolaunch().disable();

    let path = app.path();
    for dir in [path.app_config_dir(), path.app_data_dir(), path.app_local_data_dir(), path.app_cache_dir(), path.app_log_dir()]
        .into_iter()
        .flatten()
    {
        let _ = std::fs::remove_dir_all(dir);
    }

    if let Ok(exe) = std::env::current_exe() {
        uninstall(&exe);
    }
    std::process::exit(0);
}

#[cfg(target_os = "windows")]
fn uninstall(exe: &Path) {
    use std::os::windows::process::CommandExt;
    const DETACHED: u32 = 0x0000_0008;
    const NO_WINDOW: u32 = 0x0800_0000;
    let Some(dir) = exe.parent() else { return };
    if cfg!(feature = "store") {
        // Version du Microsoft Store : le paquet installé à cet endroit est retiré.
        let script = format!(
            "Start-Sleep 3; Get-AppxPackage | Where-Object {{ $_.InstallLocation -eq '{}' }} | Remove-AppxPackage",
            dir.display().to_string().replace('\'', "''")
        );
        let _ = Command::new("powershell").args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script]).creation_flags(DETACHED | NO_WINDOW).spawn();
    } else {
        // Installeur NSIS : son désinstalleur, en silence (il se copie ailleurs pour tout effacer).
        let _ = Command::new(dir.join("uninstall.exe")).arg("/S").creation_flags(DETACHED | NO_WINDOW).spawn();
    }
}

#[cfg(target_os = "macos")]
fn uninstall(exe: &Path) {
    // …/Symposium.app/Contents/MacOS/symposium-desktop
    if let Some(bundle) = exe.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app")) {
        let _ = Command::new("/bin/sh").args(["-c", "sleep 2; rm -rf \"$0\"", &bundle.display().to_string()]).spawn();
    }
}

#[cfg(target_os = "linux")]
fn uninstall(_exe: &Path) {
    // AppImage : le fichier lui-même. Un paquet du système (.deb) se retire avec ses outils.
    if let Ok(image) = std::env::var("APPIMAGE") {
        let _ = Command::new("/bin/sh").args(["-c", "sleep 2; rm -f \"$0\"", &image]).spawn();
    }
}
