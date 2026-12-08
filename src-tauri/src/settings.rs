//! Réglages de l'application, gardés dans un fichier JSON du dossier de configuration.

use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub const DEFAULT_SITE: &str = "https://symposium-gaming.com";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Adresse du site (modifiable pour les tests).
    pub site_url: String,
    /// Jeton personnel, créé sur le profil du site (symp_…).
    pub token: String,
    /// Chemin complet du fichier SavedVariables\Symposium.lua surveillé.
    pub saved_variables: String,
    /// Horodatage (jeu) du dernier export envoyé : on n'envoie pas deux fois le même.
    pub last_export_at: Option<i64>,
    /// Résultat du dernier envoi, affiché dans la fenêtre.
    pub last_sync: Option<SyncReport>,
    /// Mettre à jour l'addon Symposium tout seul (version stable du site).
    pub update_addon: bool,
    /// Recevoir la bêta de l'addon (branche addon-beta du site) quand il y en a une.
    pub beta_addon: bool,
    /// Envoyer les combats de boss du journal de combat (/combatlog en jeu).
    pub upload_combat_logs: bool,
    /// Résultat du dernier envoi d'un combat.
    pub last_combat: Option<SyncReport>,
    /// Empreintes des fins de raid déjà envoyées (les 30 dernières).
    pub sent_raids: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { site_url: DEFAULT_SITE.into(), token: String::new(), saved_variables: String::new(), last_export_at: None, last_sync: None, update_addon: true, beta_addon: false, upload_combat_logs: true, last_combat: None, sent_raids: Vec::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SyncReport {
    /// Secondes depuis 1970.
    pub at: i64,
    pub ok: bool,
    pub message: String,
    pub character: Option<String>,
    pub url: Option<String>,
    /// Horodatage de l'export du jeu concerné (secondes).
    #[serde(default)]
    pub export_at: Option<i64>,
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let mut settings: Self = fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        // Un dossier enregistré par une version précédente : le fichier qu'il contient.
        settings.saved_variables = crate::savedvars::resolve(&settings.saved_variables);
        settings
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(dir.join("settings.json"), json).map_err(|e| e.to_string())
    }

    pub fn ready(&self) -> bool {
        !self.token.trim().is_empty() && !self.saved_variables.trim().is_empty()
    }
}

/// Les seuls sites à qui l'application envoie le jeton : le site de la guilde et sa bêta. Une adresse
/// venue de l'interface (réglages, test de connexion) est refusée si elle n'en fait pas partie.
pub const ALLOWED_SITES: [&str; 2] = ["https://symposium-gaming.com", "https://beta.symposium-gaming.com"];

/// L'adresse nettoyée si elle est autorisée, sinon une erreur lisible.
pub fn allowed_site(url: &str) -> Result<String, String> {
    let clean = url.trim().trim_end_matches('/').to_string();
    if ALLOWED_SITES.contains(&clean.as_str()) {
        Ok(clean)
    } else {
        Err(format!("Adresse du site refusée : {clean}. Seuls symposium-gaming.com et sa bêta sont acceptés."))
    }
}

#[cfg(test)]
mod site_tests {
    use super::allowed_site;

    #[test]
    fn n_accepte_que_le_site_de_la_guilde() {
        assert_eq!(allowed_site("https://symposium-gaming.com/").as_deref(), Ok("https://symposium-gaming.com"));
        assert_eq!(allowed_site(" https://beta.symposium-gaming.com ").as_deref(), Ok("https://beta.symposium-gaming.com"));
        assert!(allowed_site("http://symposium-gaming.com").is_err());
        assert!(allowed_site("https://symposium-gaming.com.evil.example").is_err());
        assert!(allowed_site("https://evil.example").is_err());
    }
}
