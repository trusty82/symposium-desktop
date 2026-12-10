//! Appels au site (/api/desktop/…) avec le jeton personnel.

use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Me {
    pub name: String,
    pub member: bool,
    pub council: bool,
    pub addon_version: Option<String>,
    /// Bêta de l'addon, seulement si elle est plus récente que la stable (site récent).
    #[serde(default)]
    pub addon_beta_version: Option<String>,
    pub characters: Vec<MeCharacter>,
    /// Prochain évènement où l'on est inscrit (site v2), pour le rappel de l'application.
    #[serde(default)]
    pub next_event: Option<serde_json::Value>,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MeCharacter {
    pub name: String,
    pub level: i64,
    pub class: String,
    // Champs ajoutés avec la page Personnages (0.13) : absents d'un site plus ancien.
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub class_name: Option<String>,
    #[serde(default)]
    pub class_color: Option<String>,
    #[serde(default)]
    pub race_name: Option<String>,
    #[serde(default)]
    pub spec: Option<String>,
    #[serde(default)]
    pub item_level: Option<f64>,
    /// Le préféré : celui choisi, sinon le plus avancé.
    #[serde(default)]
    pub main: bool,
    /// Préféré choisi par le joueur (pas seulement le plus avancé).
    #[serde(default)]
    pub main_chosen: bool,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Characters {
    pub characters: Vec<MeCharacter>,
}

#[derive(Deserialize)]
pub struct Uploaded {
    pub name: String,
    pub created: bool,
    pub url: String,
}

fn client() -> Client {
    Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("SymposiumDesktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("client HTTP")
}

fn url(site: &str, path: &str) -> String {
    format!("{}/api/desktop{}", site.trim_end_matches('/'), path)
}

/// Erreur lisible à partir de la réponse du site.
fn error(response: Response) -> String {
    let status = response.status().as_u16();
    let body: serde_json::Value = response.json().unwrap_or_default();
    let detail = body["errors"]["code"][0].as_str().or(body["message"].as_str()).unwrap_or("");
    match status {
        401 => "Jeton invalide ou révoqué : crée-en un nouveau dans ton profil sur le site.".into(),
        403 => "Accès réservé aux membres de Symposium.".into(),
        422 => format!("Export refusé par le site : {detail}"),
        429 => "Trop de demandes : réessaie dans une minute.".into(),
        413 => "Envoi trop gros pour le site.".into(),
        _ => format!("Erreur du site ({status}) {detail}"),
    }
}

pub fn me(site: &str, token: &str) -> Result<Me, String> {
    let response = client().get(url(site, "/me")).bearer_auth(token.trim()).header("Accept", "application/json").send().map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json().map_err(|e| format!("Réponse du site illisible : {e}"))
}

/// Choisit le personnage préféré du compte ; renvoie la liste mise à jour.
pub fn set_main(site: &str, token: &str, id: i64) -> Result<Characters, String> {
    let response = client()
        .put(url(site, &format!("/characters/{id}/main")))
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .send()
        .map_err(|e| format!("Site injoignable : {e}"))?;
    if response.status().as_u16() == 404 {
        return Err("Personnage introuvable sur ton compte : actualise la liste.".into());
    }
    if !response.status().is_success() { return Err(error(response)); }
    response.json().map_err(|e| format!("Réponse du site illisible : {e}"))
}

pub fn upload(site: &str, token: &str, code: &str) -> Result<Uploaded, String> {
    let response = client()
        .post(url(site, "/characters"))
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "code": code }))
        .send()
        .map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json().map_err(|e| format!("Réponse du site illisible : {e}"))
}

#[derive(Deserialize)]
pub struct RaidUploaded {
    pub stored: bool,
    #[serde(default)]
    pub new: bool,
}

/// Fin de raid de l'addon (SYMPR1) : rangée sur le site « à valider » par le Conseil.
/// Err((message, définitif)) : définitif quand renvoyer le même code ne servirait à rien.
pub fn upload_raid(site: &str, token: &str, code: &str) -> Result<RaidUploaded, (String, bool)> {
    let response = client()
        .post(url(site, "/epgp/raids"))
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "code": code }))
        .send()
        .map_err(|e| (format!("Site injoignable : {e}"), false))?;
    let status = response.status().as_u16();
    if !response.status().is_success() {
        return Err((error(response), matches!(status, 403 | 404 | 413 | 422)));
    }
    response.json().map_err(|e| (format!("Réponse du site illisible : {e}"), false))
}

/// Zip de l'addon (version stable du site).
/// Le zip de l'addon : la bêta si `beta` et qu'il y en a une plus récente, sinon la stable.
pub fn download_addon(site: &str, token: &str, beta: bool) -> Result<Vec<u8>, String> {
    let response = client().get(url(site, if beta { "/addon?canal=beta" } else { "/addon" })).bearer_auth(token.trim()).send().map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.bytes().map(|b| b.to_vec()).map_err(|e| format!("Téléchargement de l’addon interrompu : {e}"))
}

/// Combat d'un envoi groupé : reçu (nouveau ou déjà là), ou refusé.
#[derive(Deserialize)]
pub struct BatchResult {
    #[serde(default)]
    pub created: bool,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct BatchUploaded {
    pub results: Vec<BatchResult>,
    pub created: u32,
    pub known: u32,
    pub failed: u32,
}

/// Erreur passagère (site injoignable, trop de demandes) : l'envoi est retenté plus tard.
pub fn retryable(message: &str) -> bool {
    message.starts_with("Site injoignable") || message.starts_with("Trop de demandes")
}

/// Combats au plus par envoi, et taille au plus d'un envoi (un raid de 40 détaillé pèse lourd).
const BATCH: usize = 40;
const BATCH_BYTES: usize = 3 * 1024 * 1024;

/// Découpe des combats en envois : jusqu'à 40 combats et 3 Mo chacun (un seul combat plus gros part seul).
pub fn batches(encounters: &[crate::combatlog::Encounter]) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    let (mut start, mut bytes) = (0, 0);
    for (i, e) in encounters.iter().enumerate() {
        let size = serde_json::to_vec(e).map(|v| v.len()).unwrap_or(0);
        if i > start && (i - start >= BATCH || bytes + size > BATCH_BYTES) {
            out.push(start..i);
            start = i;
            bytes = 0;
        }
        bytes += size;
    }
    if start < encounters.len() {
        out.push(start..encounters.len());
    }
    out
}

/// Plusieurs combats en un seul envoi : le trash d'une instance et le boss qui suit (1.5.0).
pub fn upload_encounters(site: &str, token: &str, encounters: &[crate::combatlog::Encounter]) -> Result<BatchUploaded, String> {
    let response = Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("SymposiumDesktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("client HTTP")
        .post(url(site, "/encounters/batch"))
        .bearer_auth(token.trim())
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "encounters": encounters }))
        .send()
        .map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json().map_err(|e| format!("Réponse du site illisible : {e}"))
}

#[derive(Deserialize)]
pub struct Standings {
    pub code: String,
    #[serde(default)]
    pub members: Vec<serde_json::Value>,
}

/// Classement EPGP du site, en code SYMPE1 pour l'addon (membres seulement).
pub fn standings(site: &str, token: &str) -> Result<Standings, String> {
    let response = client().get(url(site, "/epgp/standings")).bearer_auth(token.trim()).header("Accept", "application/json").send().map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json::<Standings>().map_err(|e| format!("Réponse du site illisible : {e}"))
}

#[derive(Deserialize)]
pub struct Events {
    pub code: String,
    /// Les évènements en clair (début et fin en secondes) : l'application relit plus souvent autour d'eux.
    #[serde(default)]
    pub events: Vec<EventTimes>,
}

#[derive(Deserialize, Clone, Copy, Debug)]
pub struct EventTimes {
    pub start: i64,
    #[serde(default)]
    pub end: Option<i64>,
}

impl Events {
    /// Un évènement commence dans l'heure, ou est en cours : les changements de dernière minute
    /// (inscriptions, banc) doivent arriver vite dans l'addon.
    pub fn near(&self, now: i64) -> bool {
        self.events.iter().any(|e| now >= e.start - 3600 && now <= e.end.unwrap_or(e.start + 4 * 3600))
    }
}

/// Évènements Discord à venir (les siens, tous pour le Conseil), en code SYMPV1 pour l'addon.
pub fn events(site: &str, token: &str) -> Result<Events, String> {
    let response = client().get(url(site, "/evenements")).bearer_auth(token.trim()).header("Accept", "application/json").send().map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json::<Events>().map_err(|e| format!("Réponse du site illisible : {e}"))
}

#[derive(Deserialize)]
pub struct Sync {
    pub code: String,
}

/// Protocole SYMP2 (site v2) : la part de chaque module (évènements, EPGP, message du Conseil,
/// version de l'addon) en un seul paquet pour l'addon. Err sur un site d'avant la v2 (404).
pub fn sync(site: &str, token: &str) -> Result<Sync, String> {
    let response = client().get(url(site, "/v2/sync")).bearer_auth(token.trim()).header("Accept", "application/json").send().map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json::<Sync>().map_err(|e| format!("Réponse du site illisible : {e}"))
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PairStart {
    pub code: String,
    pub secret: String,
    pub url: String,
    pub expires_in: u64,
    pub interval: u64,
}

/// « Se connecter avec le site » : un code court, à autoriser sur la page du site ouverte dans le navigateur.
pub fn pair_start(site: &str, device: &str) -> Result<PairStart, String> {
    let response = client()
        .post(url(site, "/pair"))
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "device": device }))
        .send()
        .map_err(|e| format!("Site injoignable : {e}"))?;
    if !response.status().is_success() { return Err(error(response)); }
    response.json().map_err(|e| format!("Réponse du site illisible : {e}"))
}

pub enum Pairing {
    Pending,
    Approved { token: String, name: String },
    Expired,
}

/// Où en est le code : en attente, autorisé (le jeton, remis une seule fois) ou expiré.
pub fn pair_poll(site: &str, secret: &str) -> Result<Pairing, String> {
    let response = client()
        .post(url(site, "/pair/poll"))
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "secret": secret }))
        .send()
        .map_err(|e| format!("Site injoignable : {e}"))?;
    match response.status().as_u16() {
        202 => Ok(Pairing::Pending),
        410 => Ok(Pairing::Expired),
        200 => {
            let body: serde_json::Value = response.json().map_err(|e| format!("Réponse du site illisible : {e}"))?;
            let token = body["token"].as_str().ok_or("Réponse du site sans jeton.")?.to_string();
            Ok(Pairing::Approved { token, name: body["name"].as_str().unwrap_or("").to_string() })
        }
        _ => Err(error(response)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relit_plus_souvent_autour_d_un_evenement() {
        let events = Events { code: String::new(), events: vec![EventTimes { start: 10_000, end: Some(20_000) }] };
        assert!(!events.near(10_000 - 3601));
        assert!(events.near(10_000 - 3600));
        assert!(events.near(15_000));
        assert!(!events.near(20_001));
        let open = Events { code: String::new(), events: vec![EventTimes { start: 10_000, end: None }] };
        assert!(open.near(10_000 + 4 * 3600) && !open.near(10_001 + 4 * 3600));
        let parsed: Events = serde_json::from_str(r#"{"code":"SYMPV1:x","events":[{"id":"a","start":5,"end":9,"title":"Raid"}]}"#).unwrap();
        assert!(parsed.near(9));
    }
}
