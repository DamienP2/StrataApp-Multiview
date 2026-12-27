//! Strata Multiview : des mosaïques composées ici, chacune une sortie du Core. Un plugin derrière le
//! Core (docs/APPLIS.md du Core) : il écoute sur `STRATA_APP_BIND`, le Core le relaie et dit qui est
//! connecté ; ses sources et ses sorties se relient dans le Routage du Core.
mod alarms;
mod api;
mod compose;
mod core;
mod dests;
mod feeds;
mod images;
mod live;
mod model;
mod paint;
mod scale;
mod screen;
mod sound;
mod strata;
mod tally;
mod user;

use axum::{
    extract::State,
    http::{header, HeaderMap, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use model::Config;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex, RwLock,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use strata_mxl::Mxl;
use tokio::sync::watch;
use user::User;

pub type ApiResult<T> = Result<T, (StatusCode, String)>;

/// Une demande qui ne va pas.
pub fn bad(m: &str) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, m.into())
}

pub fn admin(me: &User) -> ApiResult<()> {
    me.admin.then_some(()).ok_or((StatusCode::FORBIDDEN, "only the server administrators".into()))
}

/// Du travail bloquant (fichiers, appels au Core) hors des fils d'axum.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> ApiResult<T> {
    tokio::task::spawn_blocking(f).await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

/// L'heure, en millisecondes.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

/// Un identifiant neuf, court, sûr dans un chemin.
pub fn new_id() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
    format!("{t:x}{:02x}", N.fetch_add(1, Ordering::Relaxed) & 0xff)
}

pub struct App {
    pub data_dir: PathBuf,
    pub core: core::Core,
    config: RwLock<Arc<Config>>,
    /// Change avec les réglages et les sources.
    pub rev: watch::Sender<u64>,
    mxl: Mutex<(Option<Arc<Mxl>>, Option<String>)>,
    zone: RwLock<jiff::tz::TimeZone>,
    pub feeds: feeds::Feeds,
    pub tally: tally::Tallies,
    pub alarms: alarms::Alarms,
    pub screens: screen::Screens,
    pub shots: live::Shots,
    pub dests: dests::Dests,
    wake: (Mutex<bool>, Condvar),
}

impl App {
    pub fn new(data_dir: PathBuf, core_url: &str) -> App {
        App {
            core: core::Core::new(core_url),
            config: RwLock::new(Arc::new(model::load(&data_dir))),
            rev: watch::channel(0).0,
            mxl: Mutex::default(),
            zone: RwLock::new(jiff::tz::TimeZone::system()),
            feeds: Default::default(),
            tally: Default::default(),
            alarms: alarms::Alarms::load(&data_dir),
            screens: Default::default(),
            shots: Default::default(),
            dests: Default::default(),
            wake: Default::default(),
            data_dir,
        }
    }

    pub fn config(&self) -> Arc<Config> {
        self.config.read().unwrap().clone()
    }

    /// Change les réglages : gardés sur le disque avant d'être pris.
    pub fn change<T>(&self, f: impl FnOnce(&mut Config) -> Result<T, String>) -> ApiResult<T> {
        let mut c = self.config.write().unwrap();
        let mut new = (**c).clone();
        let r = f(&mut new).map_err(|e| bad(&e))?;
        if new != **c {
            let b = serde_json::to_vec_pretty(&new).map_err(|e| bad(&e.to_string()))?;
            model::write(&model::path(&self.data_dir), &b).map_err(|e| {
                tracing::error!("ERROR the settings are not kept: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "the settings cannot be written".to_string())
            })?;
            *c = Arc::new(new);
            drop(c);
            self.rev.send_modify(|r| *r += 1);
        }
        Ok(r)
    }

    /// MXL, ouvert au premier besoin sur le domaine que donne le Core (ou `STRATA_MXL_DOMAIN`).
    pub fn mxl(&self) -> Option<Arc<Mxl>> {
        let mut m = self.mxl.lock().unwrap();
        if m.0.is_none() {
            let given = std::env::var("STRATA_MXL_DOMAIN").ok().filter(|d| !d.is_empty());
            let domain = given.or_else(|| self.core.mxl_domain())?;
            match Mxl::open_at(Path::new(&domain)) {
                Ok(x) => {
                    tracing::info!("MXL {} on {domain}", x.version);
                    m.0 = Some(Arc::new(x));
                }
                Err(e) => {
                    if m.1.as_ref() != Some(&e) {
                        tracing::warn!("WARN MXL: {e}");
                        m.1 = Some(e);
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        }
        m.0.clone()
    }

    /// L'heure du serveur, dans son fuseau.
    pub fn time(&self) -> (u32, u32, u32) {
        let t = jiff::Timestamp::now().to_zoned(self.zone.read().unwrap().clone());
        (t.hour() as u32, t.minute() as u32, t.second() as u32)
    }

    /// Revoir les sources maintenant.
    pub fn poke(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_all();
    }
}

/// Suit les sources du Core, les écrans et les ports du tally, toutes les deux secondes.
fn follow(app: &Arc<App>) {
    let mut zone = String::new();
    let mut n = 0u32;
    loop {
        let c = app.config();
        if let Ok(l) = app.core.sources() {
            let want: Vec<(String, core::Source)> = c
                .inputs
                .iter()
                .map(|i| {
                    let found = l.iter().find(|s| s.key == i.source).cloned();
                    let s = found.unwrap_or_else(|| {
                        let old = app
                            .feeds
                            .get(&i.id)
                            .map(|f| f.source.read().unwrap().clone())
                            .filter(|s| s.key == i.source);
                        core::Source {
                            gone: true,
                            ..old.unwrap_or(core::Source {
                                key: i.source.clone(),
                                name: i.name.clone(),
                                ..Default::default()
                            })
                        }
                    });
                    (i.id.clone(), s)
                })
                .collect();
            let before: Vec<_> =
                want.iter().map(|(id, _)| app.feeds.get(id).map(|f| f.source.read().unwrap().clone())).collect();
            let new = want.iter().zip(&before).any(|((_, s), b)| b.as_ref() != Some(s));
            app.feeds.follow(app, want.clone());
            let renamed = c
                .inputs
                .iter()
                .any(|i| want.iter().any(|(id, s)| *id == i.id && !s.name.is_empty() && s.name != i.name));
            if renamed {
                let _ = app.change(|c| {
                    for i in &mut c.inputs {
                        if let Some((_, s)) =
                            want.iter().find(|(id, s)| *id == i.id && s.key == i.source && !s.name.is_empty())
                        {
                            i.name = s.name.clone();
                        }
                    }
                    Ok(())
                });
            } else if new {
                app.rev.send_modify(|r| *r += 1);
            }
        }
        app.screens.follow(app);
        app.tally.listen(app, &c.mixers);
        if n.is_multiple_of(30) {
            if let Some(z) = app.core.timezone().filter(|z| *z != zone) {
                if let Ok(t) = jiff::tz::TimeZone::get(&z) {
                    *app.zone.write().unwrap() = t;
                    zone = z;
                }
            }
            let layouts = c.screens.iter().flat_map(|s| s.memories.iter().map(|m| &m.layout).chain([&s.layout]));
            let used: Vec<&str> = layouts.flat_map(|l| l.items.iter().filter_map(|i| i.img.as_deref())).collect();
            images::clean(&app.data_dir, &used);
        }
        n = n.wrapping_add(1);
        let g = app.wake.0.lock().unwrap();
        let (mut g, _) = app.wake.1.wait_timeout_while(g, Duration::from_secs(2), |w| !*w).unwrap();
        *g = false;
    }
}

/// Ce que le Core lit des sources montrées : le timecode d'une entrée SDI ; le demander garde ouverte
/// une source à la demande.
fn status(app: &App) {
    loop {
        for f in app.feeds.all().into_iter().filter(|f| f.shown()) {
            let s = f.source.read().unwrap().clone();
            if s.gone || s.app.is_some() {
                continue;
            }
            let Ok(v) = app.core.status(&s.key) else { continue };
            let tc = v["timecode"].as_str().and_then(|t| {
                let l: Vec<u8> = t.split([':', ';', '.']).filter_map(|p| p.parse().ok()).collect();
                l.try_into().ok()
            });
            f.say_timecode(tc);
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[derive(rust_embed::RustEmbed)]
#[folder = "web/dist"]
#[allow_missing = true]
struct Web;

/// L'interface (React), servie par le binaire ; toute autre adresse rend la page.
async fn web(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let (file, path) = match Web::get(path) {
        Some(f) if !path.is_empty() => (f, path.to_string()),
        _ => match Web::get("index.html") {
            Some(f) => (f, "index.html".to_string()),
            None => return (StatusCode::NOT_FOUND, "the interface is not built (web/dist)").into_response(),
        },
    };
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
    ([(header::CONTENT_TYPE, mime.as_ref().to_string()), (header::CACHE_CONTROL, cache.to_string())], file.data)
        .into_response()
}

/// Qui est connecté, ce qu'il peut faire, l'heure du serveur.
async fn me(State(s): State<Arc<App>>, headers: HeaderMap, me: User) -> Json<Value> {
    let zone = s.zone.read().unwrap().iana_name().map(str::to_string);
    Json(json!({
        "user": me,
        "rights": user::RIGHTS.iter().filter(|r| me.can(r)).collect::<Vec<_>>(),
        "version": env!("CARGO_PKG_VERSION"),
        "timezone": zone,
        "now": now_ms(),
        "cockpit": headers.get("x-strata-cockpit").and_then(|v| v.to_str().ok()),
    }))
}

pub fn router(app: Arc<App>) -> Router {
    Router::new().route("/api/me", get(me)).merge(strata::routes()).merge(api::routes()).fallback(web).with_state(app)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(false)
        .init();
    if std::env::args().any(|a| a == "--version" || a == "-V") {
        println!("strata-multiview {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let env = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    let bind = env("STRATA_APP_BIND", "127.0.0.1:8109");
    let core_url = env("STRATA_CORE_URL", "http://127.0.0.1:8080");
    let data_dir = PathBuf::from(env("STRATA_APP_DATA", "data"));
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        tracing::error!("ERROR cannot create {}: {e}", data_dir.display());
    }
    let data_dir = data_dir.canonicalize().unwrap_or(data_dir);
    let app = Arc::new(App::new(data_dir, &core_url));
    tracing::info!("Strata Multiview {} on {bind}, Core {core_url}", env!("CARGO_PKG_VERSION"));
    type Job = fn(&Arc<App>);
    let jobs: [(&str, Job); 8] = [
        ("mv-suivi", |a| follow(a)),
        ("mv-etat", |a| status(a)),
        ("mv-son", |a| feeds::listen(a)),
        ("mv-vignettes", |a| live::sources(a)),
        ("mv-alarmes", |a| alarms::watch(a)),
        ("mv-alertes", |a| alarms::tell(a)),
        ("mv-plugins", |a| tally::ask(a)),
        ("mv-sorties", |a| dests::Dests::run(a)),
    ];
    for (name, job) in jobs {
        let app = app.clone();
        std::thread::Builder::new().name(name.into()).spawn(move || job(&app)).expect("a thread");
    }
    let listener = match tokio::net::TcpListener::bind(&bind).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("ERROR cannot listen on {bind}: {e}");
            std::process::exit(1);
        }
    };
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM");
    // Les pages ouvertes ne retiennent pas l'arrêt.
    tokio::select! {
        r = async { axum::serve(listener, router(app.clone())).await } => {
            if let Err(e) = r {
                tracing::error!("ERROR {e}");
            }
        }
        _ = term.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    let _ = tokio::task::spawn_blocking(move || {
        app.alarms.save();
        app.dests.give_back(&app)
    })
    .await;
    tracing::info!("Strata Multiview stopped");
    std::process::exit(0);
}
