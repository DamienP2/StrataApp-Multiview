//! Ce que Multiview demande au Core, sur la machine (`STRATA_CORE_URL`) : ses sources
//! (`/api/sources`), ce qu'il lit d'une source (`/api/sources/status`), ses destinations
//! (`/api/apps/<id>/destinations`), le domaine MXL et le fuseau (`/api/hardware/shared`).
use serde_json::{json, Value};
use std::time::Duration;

/// L'en-tête qui nomme l'appli auprès du Core.
const APP_HEADER: &str = "X-Strata-App";

/// L'identifiant du plugin (`STRATA_APP_ID`, donné par le Core).
pub fn app_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| std::env::var("STRATA_APP_ID").unwrap_or_else(|_| "multiview".into()))
}

/// Où un plugin dit ce qui passe sur un de ses canaux.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    pub url: String,
    pub channel: String,
}

/// Une source du Core.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub key: String,
    pub name: String,
    pub kind: String,
    /// Le plugin qui l'écrit.
    pub app: Option<String>,
    pub video: Option<String>,
    pub audio: Vec<String>,
    pub data: Option<String>,
    pub live: Option<Live>,
    /// Le Core ne la donne plus.
    pub gone: bool,
}

impl Source {
    pub fn of(v: &Value) -> Option<Source> {
        let s = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        // « Strata Air » : « Air ».
        let short = |n: String| n.strip_prefix("Strata ").map(str::to_string).unwrap_or(n);
        let app = s("app").map(short);
        // « Air · Player A » pour un plugin, le nom donné dans le Core pour les autres.
        let name = if app.is_some() { s("label").or(s("name")).map(short) } else { s("name").or(s("label")) };
        Some(Source {
            key: s("key")?,
            name: name.unwrap_or_default(),
            kind: s("kind").unwrap_or_default(),
            app,
            video: s("video"),
            audio: v["audio"]
                .as_array()
                .map(|a| a.iter().filter_map(|f| f.as_str().map(str::to_string)).collect())
                .unwrap_or_default(),
            data: s("data"),
            live: v["live"]["url"].as_str().map(|u| Live {
                url: u.to_string(),
                channel: v["live"]["channel"].as_str().unwrap_or_default().to_string(),
            }),
            gone: false,
        })
    }
}

/// Un nom dans une adresse.
fn segment(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub struct Core {
    base: String,
    agent: ureq::Agent,
}

impl Core {
    pub fn new(base: &str) -> Core {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .http_status_as_error(false)
            .build();
        Core { base: base.trim_end_matches('/').to_string(), agent: agent.into() }
    }

    fn read(path: &str, r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
        let mut r = r.map_err(|e| format!("Core {path}: {e}"))?;
        let status = r.status();
        let text = r.body_mut().read_to_string().unwrap_or_default();
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if !status.is_success() {
            let said = v["error"].as_str().map_or(text, str::to_string);
            return Err(if said.trim().is_empty() {
                format!("Core {path}: {status}")
            } else {
                said.trim().chars().take(200).collect()
            });
        }
        Ok(v)
    }

    pub fn get(&self, path: &str) -> Result<Value, String> {
        Self::read(path, self.agent.get(format!("{}{path}", self.base)).header(APP_HEADER, app_id()).call())
    }

    fn post(&self, path: &str, body: &Value) -> Result<Value, String> {
        Self::read(path, self.agent.post(format!("{}{path}", self.base)).header(APP_HEADER, app_id()).send_json(body))
    }

    pub fn sources(&self) -> Result<Vec<Source>, String> {
        Ok(self.get("/api/sources")?["sources"]
            .as_array()
            .map(|l| l.iter().filter_map(Source::of).collect())
            .unwrap_or_default())
    }

    /// Ce que le Core lit d'une source ; la demander garde aussi ouverte une source à la demande.
    pub fn status(&self, key: &str) -> Result<Value, String> {
        self.get(&format!("/api/sources/status?source={}", segment(key)))
    }

    pub fn destinations(&self) -> Result<Vec<Value>, String> {
        Ok(self.get(&format!("/api/apps/{}/destinations", app_id()))?["destinations"]
            .as_array()
            .cloned()
            .unwrap_or_default())
    }

    /// Toutes les destinations qui envoient un écran, avec leur état.
    pub fn sent(&self) -> Result<Vec<Value>, String> {
        Ok(self.get(&format!("/api/apps/{}/sent", app_id()))?["destinations"].as_array().cloned().unwrap_or_default())
    }

    /// Envoie un flux de Multiview vers une destination.
    pub fn start(&self, dest: &str, flow: &str) -> Result<(), String> {
        self.post(&format!("/api/apps/{}/destinations/{}/start", app_id(), segment(dest)), &json!({ "source": flow }))
            .map(|_| ())
    }

    /// Rend une destination.
    pub fn stop(&self, dest: &str) -> Result<(), String> {
        self.post(&format!("/api/apps/{}/destinations/{}/stop", app_id(), segment(dest)), &json!({})).map(|_| ())
    }

    /// Dit au Core qu'une alarme commence ou finit : il en prévient (e-mail, webhook, SNMP).
    pub fn alert(&self, key: &str, text: &str, over: &str, active: bool) -> Result<(), String> {
        let b = json!({ "app": app_id(), "key": key, "text": text, "over": over, "active": active });
        self.post("/api/health/alerts/app", &b).map(|_| ())
    }

    pub fn mxl_domain(&self) -> Option<String> {
        self.get("/api/sources").ok()?["mxl"].as_str().filter(|d| !d.is_empty()).map(str::to_string)
    }

    pub fn timezone(&self) -> Option<String> {
        self.get("/api/hardware/shared").ok()?["clock"]["timezone"].as_str().map(str::to_string)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_source_of_the_core() {
        let v = json!({ "key": "plugin/air/A", "label": "Strata Air · Player A", "name": "Player A", "kind": "mxl", "app": "Strata Air",
                        "video": "air/a", "audio": ["air/a/audio"], "live": { "url": "http://127.0.0.1:1/x", "channel": "A" } });
        let s = Source::of(&v).unwrap();
        assert_eq!(s.app.as_deref(), Some("Air"));
        assert_eq!((s.name.as_str(), s.audio.len(), s.live.unwrap().channel.as_str()), ("Air · Player A", 1, "A"));
        let s = Source::of(&json!({ "key": "2110in/x", "label": "2110 · CAM 1", "name": "CAM 1" })).unwrap();
        assert_eq!((s.name.as_str(), s.video), ("CAM 1", None));
        assert!(Source::of(&json!({ "name": "x" })).is_none());
        assert_eq!(segment("sdi/c0/1 é"), "sdi%2Fc0%2F1%20%C3%A9");
    }
}
