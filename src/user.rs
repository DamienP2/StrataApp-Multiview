//! Qui fait la requête : le Core l'a vérifié et le dit par ses en-têtes (`X-Strata-*`) ; Multiview
//! n'a ni page de connexion ni comptes. Sans ces en-têtes (lancé à part, en développement avec
//! `STRATA_MULTIVIEW_DEV=1`), un administrateur local.
use axum::{
    extract::FromRequestParts,
    http::{request::Parts, HeaderMap, StatusCode},
};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    /// Le nom d'utilisateur.
    pub name: String,
    /// Le nom affiché.
    pub display: String,
    /// Administrateur des serveurs.
    pub admin: bool,
    pub theme: String,
    #[serde(skip)]
    pub rights: Vec<String>,
}

/// Un en-tête encodé en pourcentage.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len())
            .then(|| std::str::from_utf8(&b[i + 1..i + 3]).ok())
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Les droits de Multiview (`[[rights]]` de la fiche), donnés groupe par groupe dans le Core.
pub const RECALL: &str = "multiview.recall";
pub const SOURCE: &str = "multiview.source";
pub const SOUND: &str = "multiview.sound";
pub const TIMER: &str = "multiview.timer";
pub const ACK: &str = "multiview.ack";
pub const ALARMS: &str = "multiview.alarms";
pub const EDIT: &str = "multiview.edit";
pub const MEMORIES: &str = "multiview.memories";
pub const SCREENS: &str = "multiview.screens";
pub const TALLY: &str = "multiview.tally";
pub const RIGHTS: [&str; 10] = [RECALL, SOURCE, SOUND, TIMER, ACK, ALARMS, EDIT, MEMORIES, SCREENS, TALLY];

impl User {
    pub fn from_headers(h: &HeaderMap) -> Option<User> {
        let get = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).unwrap_or_default();
        let id = get("x-strata-user-id");
        (!id.is_empty()).then(|| User {
            id: id.to_string(),
            name: decode(get("x-strata-user")),
            display: decode(get("x-strata-user-name")),
            admin: get("x-strata-admin") == "1",
            theme: get("x-strata-theme").to_string(),
            rights: get("x-strata-rights").split(',').map(|r| r.trim().to_string()).filter(|r| !r.is_empty()).collect(),
        })
    }

    /// A-t-il ce droit ? Un administrateur les a tous.
    pub fn can(&self, right: &str) -> bool {
        self.admin || self.rights.iter().any(|r| r == right)
    }
}

/// Multiview lancé à part, pour l'essayer.
pub fn dev() -> bool {
    std::env::var("STRATA_MULTIVIEW_DEV").is_ok_and(|v| v == "1")
}

impl<S: Send + Sync> FromRequestParts<S> for User {
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        if let Some(u) = User::from_headers(&parts.headers) {
            return Ok(u);
        }
        if dev() {
            return Ok(User {
                id: "dev".into(),
                name: "dev".into(),
                display: "Développement".into(),
                admin: true,
                ..User::default()
            });
        }
        Err((StatusCode::UNAUTHORIZED, "open Multiview from Strata Core".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers() {
        let mut h = HeaderMap::new();
        assert!(User::from_headers(&h).is_none());
        h.insert("x-strata-user-id", "u1".parse().unwrap());
        h.insert("x-strata-user-name", "Ann%20L%C3%A9vy".parse().unwrap());
        let u = User::from_headers(&h).unwrap();
        assert_eq!((u.display.as_str(), u.can(RECALL), u.can(EDIT)), ("Ann Lévy", false, false));
        h.insert("x-strata-rights", "multiview.access,multiview.recall".parse().unwrap());
        let u = User::from_headers(&h).unwrap();
        assert!(u.can(RECALL) && !u.can(EDIT));
        assert_eq!(decode("100%é%"), "100%é%");
    }
    /// Les droits vérifiés ici sont ceux de la fiche, ni plus ni moins.
    #[test]
    fn the_rights_of_the_manifest() {
        let ids: Vec<&str> = include_str!("../strata-app.toml")
            .split("[[rights]]")
            .skip(1)
            .filter_map(|b| b.split("id = \"").nth(1)?.split('"').next())
            .filter(|id| *id != "multiview.access")
            .collect();
        assert_eq!(ids, RIGHTS);
    }
}
