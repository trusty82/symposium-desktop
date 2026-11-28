//! Mise à jour de l'addon Symposium dans le dossier du jeu, depuis le site
//! (version stable). Le dossier est déduit du fichier SavedVariables choisi :
//! …\<version du jeu>\WTF\Account\<compte>\SavedVariables\Symposium.lua
//!   → …\<version du jeu>\Interface\AddOns\Symposium

use crate::{api, settings::Settings};
use serde::Serialize;
use std::{cmp::Ordering, fs, io::Cursor, path::{Path, PathBuf}};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AddonStatus {
    pub dir: Option<String>,
    pub installed: Option<String>,
    pub latest: Option<String>,
    pub update_available: bool,
}

/// Dossier Interface\AddOns\Symposium correspondant au fichier SavedVariables.
pub fn addon_dir(saved_variables: &Path) -> Option<PathBuf> {
    // SavedVariables → <compte> → Account → WTF → <version du jeu>
    let flavor = saved_variables.parent()?.parent()?.parent()?.parent()?.parent()?;
    Some(flavor.join("Interface").join("AddOns").join("Symposium"))
}

/// Version lue dans Symposium.toc (« ## Version: 0.9.1 »).
pub fn installed_version(dir: &Path) -> Option<String> {
    let toc = fs::read_to_string(dir.join("Symposium.toc")).ok()?;
    toc.lines().find_map(|l| l.trim().strip_prefix("## Version:").map(|v| v.trim().to_string()))
}

/// Compare « 0.10.0 » à « 0.9.2-beta1 » : nombre par nombre ; à nombres égaux, une bêta passe avant la stable.
pub fn compare(a: &str, b: &str) -> Ordering {
    let split = |v: &str| {
        let (num, pre) = v.split_once('-').map_or((v, None), |(n, p)| (n, Some(p.to_string())));
        (num.split('.').map(|n| n.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>(), pre)
    };
    let ((na, pa), (nb, pb)) = (split(a), split(b));
    for i in 0..na.len().max(nb.len()) {
        match na.get(i).unwrap_or(&0).cmp(nb.get(i).unwrap_or(&0)) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    match (pa, pb) {
        (None, None) => Ordering::Equal,
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(x), Some(y)) => x.cmp(&y),
    }
}

/// La version à installer : la bêta si elle est cochée et qu'il y en a une, sinon la stable.
pub fn latest(settings: &Settings, me: &api::Me) -> Option<String> {
    if settings.beta_addon {
        if let Some(beta) = &me.addon_beta_version { return Some(beta.clone()); }
    }
    me.addon_version.clone()
}

pub fn status(settings: &Settings, latest: Option<String>) -> AddonStatus {
    let dir = addon_dir(Path::new(&settings.saved_variables));
    let installed = dir.as_deref().and_then(installed_version);
    let update_available = match (&installed, &latest) {
        // Bêta décochée : retour à la stable, même plus ancienne que la bêta installée.
        (Some(i), Some(l)) if !settings.beta_addon && i.contains('-') && !l.contains('-') => l != i,
        (Some(i), Some(l)) => compare(l, i) == Ordering::Greater,
        // Pas encore installé : dès que le dossier de la version du jeu existe (AddOns est créé au besoin).
        (None, Some(_)) => dir.as_ref().is_some_and(|d| d.ancestors().nth(3).is_some_and(Path::is_dir)),
        _ => false,
    };
    AddonStatus { dir: dir.map(|d| d.to_string_lossy().to_string()), installed, latest, update_available }
}

/// Télécharge et installe l'addon du site. L'ancien dossier est gardé à côté (.Symposium-ancien).
pub fn install(settings: &Settings) -> Result<String, String> {
    let dir = addon_dir(Path::new(&settings.saved_variables)).ok_or("Dossier de l’addon introuvable : choisis d’abord ton fichier Symposium.lua.")?;
    let addons = dir.parent().ok_or("Dossier AddOns introuvable.")?;
    fs::create_dir_all(addons).map_err(|e| format!("Dossier AddOns inaccessible : {e}"))?;

    let bytes = api::download_addon(&settings.site_url, &settings.token, settings.beta_addon)?;
    install_zip(&dir, bytes)
}

/// Installe le zip (dossier Symposium/…) à la place de `dir`.
pub fn install_zip(dir: &Path, bytes: Vec<u8>) -> Result<String, String> {
    let addons = dir.parent().ok_or("Dossier AddOns introuvable.")?;
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Zip de l’addon illisible : {e}"))?;

    // Extraction à côté, puis échange des dossiers : jamais d'addon à moitié copié.
    let staging = addons.join(".Symposium-maj");
    let _ = fs::remove_dir_all(&staging);
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = file.enclosed_name() else { continue };
        let Ok(relative) = name.strip_prefix("Symposium") else { continue };
        let target = staging.join(relative);
        if file.is_dir() {
            fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut file, &mut out).map_err(|e| e.to_string())?;
        }
    }
    let version = installed_version(&staging).ok_or("Le zip de l’addon ne contient pas Symposium.toc.")?;

    let backup = addons.join(".Symposium-ancien");
    let _ = fs::remove_dir_all(&backup);
    if dir.exists() {
        fs::rename(dir, &backup).map_err(|e| format!("Impossible de remplacer l’addon (fichier ouvert ?) : {e}"))?;
    }
    if let Err(e) = fs::rename(&staging, dir) {
        let _ = fs::rename(&backup, dir);
        return Err(format!("Installation de l’addon impossible : {e}"));
    }
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bascule_entre_la_beta_et_la_stable() {
        let root = std::env::temp_dir().join("symposium-desktop-beta-test");
        let _ = fs::remove_dir_all(&root);
        let saved = root.join("WTF/Account/COMPTE/SavedVariables/Symposium.lua");
        let addon = root.join("Interface/AddOns/Symposium");
        fs::create_dir_all(&addon).unwrap();
        let me = |beta: Option<&str>| api::Me {
            name: "Wav".into(), member: true, council: false, addon_version: Some("0.11.0".into()),
            addon_beta_version: beta.map(String::from), characters: vec![], next_event: None };
        let mut settings = Settings { saved_variables: saved.to_string_lossy().to_string(), ..Settings::default() };

        // Bêta cochée : on la reçoit si le site en a une, sinon la stable.
        fs::write(addon.join("Symposium.toc"), "## Version: 0.11.0\n").unwrap();
        settings.beta_addon = true;
        assert_eq!(latest(&settings, &me(Some("0.12.0-beta1"))).as_deref(), Some("0.12.0-beta1"));
        assert_eq!(latest(&settings, &me(None)).as_deref(), Some("0.11.0"));
        assert!(status(&settings, latest(&settings, &me(Some("0.12.0-beta1")))).update_available);

        // Bêta installée puis décochée : retour à la stable.
        fs::write(addon.join("Symposium.toc"), "## Version: 0.12.0-beta1\n").unwrap();
        assert!(!status(&settings, latest(&settings, &me(Some("0.12.0-beta1")))).update_available);
        settings.beta_addon = false;
        assert_eq!(latest(&settings, &me(Some("0.12.0-beta1"))).as_deref(), Some("0.11.0"));
        assert!(status(&settings, Some("0.11.0".into())).update_available);
        // La stable de la bêta : simple mise à jour.
        assert!(status(&settings, Some("0.12.0".into())).update_available);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn compare_les_versions() {
        assert_eq!(compare("0.10.0", "0.9.2"), Ordering::Greater);
        assert_eq!(compare("0.9.1", "0.9.1"), Ordering::Equal);
        assert_eq!(compare("0.9.2", "0.9.2-beta1"), Ordering::Greater);
        assert_eq!(compare("0.9.1", "0.9.2-beta1"), Ordering::Less);
    }

    #[test]
    fn installe_le_zip_en_gardant_l_ancien() {
        use std::io::Write;
        let root = std::env::temp_dir().join("symposium-desktop-addon-test");
        let _ = fs::remove_dir_all(&root);
        let dir = root.join("Interface").join("AddOns").join("Symposium");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Symposium.toc"), "## Version: 0.9.0\n").unwrap();
        fs::write(dir.join("Ancien.lua"), "-- supprimé dans la nouvelle version").unwrap();

        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("Symposium/Symposium.toc", options).unwrap();
            zip.write_all(b"## Title: Symposium\n## Version: 0.9.2\n").unwrap();
            zip.start_file("Symposium/Epgp.lua", options).unwrap();
            zip.write_all(b"-- nouveau").unwrap();
            zip.finish().unwrap();
        }

        assert_eq!(install_zip(&dir, buffer.into_inner()).unwrap(), "0.9.2");
        assert_eq!(installed_version(&dir).as_deref(), Some("0.9.2"));
        assert!(dir.join("Epgp.lua").is_file());
        assert!(!dir.join("Ancien.lua").exists());
        // L'ancienne version est gardée à côté.
        assert_eq!(installed_version(&dir.parent().unwrap().join(".Symposium-ancien")).as_deref(), Some("0.9.0"));
    }

    #[test]
    fn deduit_le_dossier_de_l_addon() {
        let sv = Path::new("C:/WoW/_classic_beta_/WTF/Account/123#2/SavedVariables/Symposium.lua");
        assert_eq!(addon_dir(sv).unwrap(), Path::new("C:/WoW/_classic_beta_/Interface/AddOns/Symposium"));
    }
}

/// Petit addon « SymposiumDesktop », installé quand l'application est configurée :
/// il signale l'application à l'addon Symposium (journal de combat automatique si
/// `combat`) et lui apporte le classement EPGP du site (Standings.lua). Pris en
/// compte par le jeu à la connexion ou au /reload.
pub fn sync_marker(saved_variables: &Path, installed: bool, combat: bool) -> Result<bool, String> {
    let Some(main) = addon_dir(saved_variables) else { return Ok(false) };
    let marker = main.with_file_name("SymposiumDesktop");
    if !installed {
        if marker.exists() {
            fs::remove_dir_all(&marker).map_err(|e| e.to_string())?;
            return Ok(true);
        }
        return Ok(false);
    }
    // Même version d'interface que l'addon principal, pour ne pas être « périmé ».
    let interface = fs::read_to_string(main.join("Symposium.toc"))
        .ok()
        .and_then(|toc| toc.lines().find_map(|l| l.trim().strip_prefix("## Interface:").map(|v| v.trim().to_string())))
        .unwrap_or_else(|| "16001".into());
    let toc = format!(
        "## Interface: {interface}\n## Title: Symposium (application)\n## Notes: Installé par l'application Symposium : classement EPGP, évènements à inviter et journal de combat automatique.\n## Version: 4\n\nSymposiumDesktop.lua\nStandings.lua\nEvents.lua\nData.lua\n"
    );
    let lua = format!(
        "-- Installé par l'application Symposium.\nSYMPOSIUM_DESKTOP = true\nSYMPOSIUM_DESKTOP_COMBATLOG = {combat}\n"
    );
    let same = |file: &str, content: &str| fs::read_to_string(marker.join(file)).ok().as_deref() == Some(content);
    if same("SymposiumDesktop.toc", &toc) && same("SymposiumDesktop.lua", &lua) && marker.join("Standings.lua").exists() && marker.join("Events.lua").exists() && marker.join("Data.lua").exists() {
        return Ok(false);
    }
    fs::create_dir_all(&marker).map_err(|e| e.to_string())?;
    fs::write(marker.join("SymposiumDesktop.toc"), toc).map_err(|e| e.to_string())?;
    fs::write(marker.join("SymposiumDesktop.lua"), lua).map_err(|e| e.to_string())?;
    if !marker.join("Standings.lua").exists() {
        fs::write(marker.join("Standings.lua"), "-- Classement EPGP : déposé par l'application Symposium.\n").map_err(|e| e.to_string())?;
    }
    if !marker.join("Events.lua").exists() {
        fs::write(marker.join("Events.lua"), "-- Évènements à inviter : déposés par l'application Symposium.\n").map_err(|e| e.to_string())?;
    }
    if !marker.join("Data.lua").exists() {
        fs::write(marker.join("Data.lua"), "-- Données du site (SYMP2) : déposées par l'application Symposium.\n").map_err(|e| e.to_string())?;
    }
    Ok(true)
}

/// Classement EPGP du site (code SYMPE1), lu par l'addon Symposium au /reload.
pub fn write_standings(saved_variables: &Path, code: &str) -> Result<bool, String> {
    write_code(saved_variables, code, "SYMPE1:", "Standings.lua", "SYMPOSIUM_DESKTOP_STANDINGS", "Classement EPGP")
}

/// Évènements Discord à venir et leurs inscrits (code SYMPV1), pour la fenêtre d'invitations.
pub fn write_events(saved_variables: &Path, code: &str) -> Result<bool, String> {
    write_code(saved_variables, code, "SYMPV1:", "Events.lua", "SYMPOSIUM_DESKTOP_EVENTS", "Évènements à inviter")
}

/// Le paquet SYMP2 du site (toutes les parts des modules), lu par le core de l'addon 2.0 (Core.lua).
pub fn write_data(saved_variables: &Path, code: &str) -> Result<bool, String> {
    write_code(saved_variables, code, "SYMP2:", "Data.lua", "SYMPOSIUM_DESKTOP_DATA", "Données du site (SYMP2)")
}

/// Un code du site (préfixe puis base64 seulement : rien d'autre n'entre dans le Lua) dans un
/// fichier de l'addon témoin ; vrai s'il a changé.
fn write_code(saved_variables: &Path, code: &str, prefix: &str, file: &str, var: &str, what: &str) -> Result<bool, String> {
    let Some(main) = addon_dir(saved_variables) else { return Ok(false) };
    let marker = main.with_file_name("SymposiumDesktop");
    if !marker.exists() || !code.starts_with(prefix) || !code[prefix.len()..].chars().all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)) {
        return Ok(false);
    }
    let lua = format!("-- {what} : déposé par l'application Symposium.\n{var} = \"{code}\"\n");
    if fs::read_to_string(marker.join(file)).ok().as_deref() == Some(lua.as_str()) {
        return Ok(false);
    }
    fs::write(marker.join(file), lua).map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod marker_tests {
    use super::*;

    #[test]
    fn installe_et_retire_l_addon_temoin() {
        let root = std::env::temp_dir().join(format!("symposium-marqueur-{}", std::process::id()));
        let sv = root.join("_classic_beta_/WTF/Account/COMPTE/SavedVariables/Symposium.lua");
        let main = root.join("_classic_beta_/Interface/AddOns/Symposium");
        fs::create_dir_all(&main).unwrap();
        fs::write(main.join("Symposium.toc"), "## Interface: 16002\n## Version: 0.11.0\n").unwrap();
        let marker = main.with_file_name("SymposiumDesktop");

        assert_eq!(sync_marker(&sv, true, true), Ok(true));
        let toc = fs::read_to_string(marker.join("SymposiumDesktop.toc")).unwrap();
        assert!(toc.starts_with("## Interface: 16002\n"));
        assert!(toc.contains("Standings.lua"));
        assert!(fs::read_to_string(marker.join("SymposiumDesktop.lua")).unwrap().contains("SYMPOSIUM_DESKTOP_COMBATLOG = true"));
        // Déjà en place : rien à refaire ; envoi des combats coupé : réécrit.
        assert_eq!(sync_marker(&sv, true, true), Ok(false));
        assert_eq!(sync_marker(&sv, true, false), Ok(true));
        assert!(fs::read_to_string(marker.join("SymposiumDesktop.lua")).unwrap().contains("SYMPOSIUM_DESKTOP_COMBATLOG = false"));

        // Classement EPGP déposé (et refusé s'il n'a pas la forme d'un code).
        assert_eq!(write_standings(&sv, "SYMPE1:abc+/="), Ok(true));
        assert!(fs::read_to_string(marker.join("Standings.lua")).unwrap().contains("SYMPOSIUM_DESKTOP_STANDINGS = \"SYMPE1:abc+/=\""));
        assert_eq!(write_standings(&sv, "SYMPE1:abc+/="), Ok(false));
        assert_eq!(write_standings(&sv, "SYMPE1:\"); os.exit()--"), Ok(false));
        // Évènements à inviter : même garde, leur propre fichier, listé dans le TOC.
        assert!(toc.contains("Events.lua"));
        assert_eq!(write_events(&sv, "SYMPV1:xyz="), Ok(true));
        assert_eq!(write_data(&sv, "SYMP2:abc+/="), Ok(true));
        assert!(fs::read_to_string(marker.join("Data.lua")).unwrap().contains("SYMPOSIUM_DESKTOP_DATA = \"SYMP2:abc+/=\""));
        assert_eq!(write_data(&sv, "SYMPV1:abc="), Ok(false));
        assert!(fs::read_to_string(marker.join("Events.lua")).unwrap().contains("SYMPOSIUM_DESKTOP_EVENTS = \"SYMPV1:xyz=\""));
        assert_eq!(write_events(&sv, "SYMPE1:xyz="), Ok(false));

        assert_eq!(sync_marker(&sv, false, false), Ok(true));
        assert!(!marker.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
