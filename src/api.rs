//! L'API de Multiview : les écrans, leurs mémoires, les images, le tally.
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::{
    bad, blocking,
    feeds::Trouble,
    images, live,
    model::{Config, Layout, Memory, Mixer, Rule, Screen, FORMATS},
    new_id, now_ms, screen,
    user::{self, User},
    ApiResult, App,
};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/state", get(state))
        .route("/api/live", get(live::open))
        .route("/api/screens", post(add))
        .route("/api/screens/{id}", put(edit).delete(remove))
        .route("/api/screens/{id}/outputs", get(outputs))
        .route("/api/screens/{id}/items/{item}/source", put(source))
        .route("/api/screens/{id}/items/{item}/start", post(start))
        .route("/api/screens/{id}/memories", post(keep))
        .route("/api/screens/{id}/memories/{mid}", put(rename).delete(forget))
        .route("/api/screens/{id}/memories/{mid}/recall", post(recall))
        .route("/api/images", post(image).layer(DefaultBodyLimit::max(24 << 20)))
        .route("/api/images/{id}", get(picture))
        .route("/api/screens/{id}/sound", put(sound))
        .route("/api/alarms", get(history))
        .route("/api/alarms/ack", post(ack))
        .route("/api/alarms/rules", get(rules).put(rule))
        .route("/api/tally", get(tally))
        .route("/api/mixers", post(mixer))
        .route("/api/mixers/{id}", put(mixer_edit).delete(mixer_remove))
        .route("/api/mixers/{id}/number", put(number))
}

/// Refuse le geste sans ce droit.
fn need(me: &User, right: &str) -> ApiResult<()> {
    me.can(right).then_some(()).ok_or((StatusCode::FORBIDDEN, "you are not allowed to do this".into()))
}

async fn state(State(s): State<Arc<App>>, _me: User) -> Json<Value> {
    let mut v = live::state(&s);
    v["alarms"] = json!(s.alarms.now());
    Json(v)
}

/// L'alarme vue par quelqu'un ; sans rien : toutes.
#[derive(Deserialize)]
struct Seen {
    s: Option<String>,
    what: Option<Trouble>,
}

async fn ack(State(s): State<Arc<App>>, me: User, Json(b): Json<Seen>) -> ApiResult<StatusCode> {
    need(&me, user::ACK)?;
    let by = if me.display.is_empty() { &me.name } else { &me.display };
    let done = s.alarms.ack(b.s.as_deref(), b.what, by);
    if !done && b.s.is_some() {
        return Err(bad("this alarm is over"));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Search {
    s: Option<String>,
    what: Option<Trouble>,
    #[serde(default)]
    skip: usize,
}

/// L'historique, le plus récent d'abord, par deux cents.
async fn history(State(s): State<Arc<App>>, _me: User, Query(q): Query<Search>) -> Json<Value> {
    let (l, more) = s.alarms.find(q.s.as_deref().filter(|x| !x.is_empty()), q.what, q.skip, 200);
    Json(json!({ "list": l, "more": more, "sources": s.alarms.names() }))
}

/// Les délais de toutes les sources, puis de chacune : ce qu'elle a en propre, ce qu'elle aurait sans.
async fn rules(State(s): State<Arc<App>>, me: User) -> ApiResult<Json<Value>> {
    need(&me, user::ALARMS)?;
    let c = s.config();
    let sources: Vec<Value> = c
        .inputs
        .iter()
        .map(|i| {
            let x = s.feeds.get(&i.id).map(|f| f.source.read().unwrap().clone()).unwrap_or_default();
            json!({ "key": i.source, "id": i.id, "name": screen::name_of(&c, &s, &i.id), "video": x.video.is_some() || x.gone,
                    "audio": !x.audio.is_empty() || x.gone, "own": c.alarms.sources.get(&i.source).copied().unwrap_or_default(),
                    "without": c.alarms.of(&i.source, false) })
        })
        .collect();
    Ok(Json(json!({ "all": c.alarms.of("", false), "sources": sources })))
}

#[derive(Deserialize)]
struct RuleOf {
    /// La clé de la source ; vide : toutes.
    #[serde(default)]
    source: String,
    rule: Rule,
}

async fn rule(State(s): State<Arc<App>>, me: User, Json(b): Json<RuleOf>) -> ApiResult<StatusCode> {
    need(&me, user::ALARMS)?;
    s.change(|c| {
        if !b.rule.check() {
            return Err("this time is not valid".into());
        }
        if b.source.is_empty() {
            c.alarms.all = b.rule;
        } else if b.rule == Rule::default() {
            c.alarms.sources.remove(&b.source);
        } else if c.inputs.iter().any(|i| i.source == b.source) {
            c.alarms.sources.insert(b.source.clone(), b.rule);
        } else {
            return Err("this source does not exist".into());
        }
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

fn named(n: &str) -> Result<String, String> {
    let n = n.trim();
    if n.is_empty() || n.chars().count() > 60 {
        return Err("give a name".into());
    }
    Ok(n.into())
}

/// Un écran : ce qui est donné change.
#[derive(Deserialize)]
struct Edit {
    name: Option<String>,
    format: Option<String>,
    layout: Option<Layout>,
}

impl Edit {
    fn on(self, s: &mut Screen) -> Result<(), String> {
        if let Some(n) = &self.name {
            s.name = named(n)?;
        }
        if let Some(f) = self.format {
            if !FORMATS.iter().any(|x| x.0 == f) {
                return Err("this format does not exist".into());
            }
            s.format = f;
        }
        if let Some(l) = self.layout {
            l.check()?;
            if l != s.layout {
                s.memory = None;
            }
            s.show(l, now_ms());
        }
        Ok(())
    }
}

fn free(c: &Config, name: &str, but: &str) -> Result<(), String> {
    if c.screens.iter().any(|s| s.id != but && s.name.eq_ignore_ascii_case(name.trim())) {
        return Err("this name is already taken".into());
    }
    Ok(())
}

async fn add(State(s): State<Arc<App>>, me: User, Json(b): Json<Edit>) -> ApiResult<Json<Value>> {
    need(&me, user::SCREENS)?;
    let id = s.change(|c| {
        if c.screens.len() >= 16 {
            return Err("16 screens at most".into());
        }
        let mut x = Screen { id: new_id(), ..Screen::default() };
        let name = b.name.clone().unwrap_or_default();
        named(&name)?;
        free(c, &name, "")?;
        b.on(&mut x)?;
        c.screens.push(x.clone());
        Ok(x.id)
    })?;
    Ok(Json(json!({ "id": id })))
}

async fn edit(
    State(s): State<Arc<App>>,
    me: User,
    Path(id): Path<String>,
    Json(b): Json<Edit>,
) -> ApiResult<StatusCode> {
    need(&me, user::EDIT)?;
    s.change(|c| {
        if let Some(n) = &b.name {
            free(c, n, &id)?;
        }
        b.on(c.screen(&id)?)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(State(s): State<Arc<App>>, me: User, Path(id): Path<String>) -> ApiResult<StatusCode> {
    need(&me, user::SCREENS)?;
    s.change(|c| {
        c.screen(&id)?;
        c.screens.retain(|x| x.id != id);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Les sorties du Core qui envoient cet écran.
async fn outputs(State(s): State<Arc<App>>, _me: User, Path(id): Path<String>) -> ApiResult<Json<Vec<Value>>> {
    let l = tokio::task::spawn_blocking(move || s.core.sent())
        .await
        .map_err(|e| e.to_string())
        .and_then(|l| l)
        .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    Ok(Json(l.into_iter().filter(|d| d["channel"] == id.as_str()).collect()))
}

#[derive(Deserialize)]
struct Pick {
    source: Option<String>,
}

/// La source d'une case, à l'écran tout de suite.
async fn source(
    State(s): State<Arc<App>>,
    me: User,
    Path((id, item)): Path<(String, String)>,
    Json(b): Json<Pick>,
) -> ApiResult<StatusCode> {
    need(&me, user::SOURCE)?;
    s.change(|c| {
        let source = b.source.clone().filter(|x| !x.is_empty());
        if source.as_ref().is_some_and(|x| !c.inputs.iter().any(|i| i.id == *x)) {
            return Err("this source does not exist".into());
        }
        let x = c.screen(&id)?;
        let i = x.layout.items.iter_mut().find(|i| i.id == item && i.k == "src").ok_or("this screen has changed")?;
        i.s = source;
        x.memory = None;
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// La source dont le son sort avec l'écran (aucune : muet).
async fn sound(
    State(s): State<Arc<App>>,
    me: User,
    Path(id): Path<String>,
    Json(b): Json<Pick>,
) -> ApiResult<StatusCode> {
    need(&me, user::SOUND)?;
    s.change(|c| {
        let source = b.source.clone().filter(|x| !x.is_empty());
        if source.as_ref().is_some_and(|x| !c.inputs.iter().any(|i| i.id == *x)) {
            return Err("this source does not exist".into());
        }
        let x = c.screen(&id)?;
        if x.layout.sound != source {
            (x.layout.sound, x.memory) = (source, None);
        }
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Un compte à rebours d'une durée repart de son début.
async fn start(State(s): State<Arc<App>>, me: User, Path((id, item)): Path<(String, String)>) -> ApiResult<StatusCode> {
    need(&me, user::TIMER)?;
    s.change(|c| {
        let x = c.screen(&id)?;
        let t = x.started.get_mut(&item).ok_or("this screen has changed")?;
        *t = now_ms();
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Name {
    name: Option<String>,
    /// Remplacer ce qui est gardé par ce qui est à l'écran.
    #[serde(default)]
    replace: bool,
}

/// Garde ce qui est à l'écran.
async fn keep(
    State(s): State<Arc<App>>,
    me: User,
    Path(id): Path<String>,
    Json(b): Json<Name>,
) -> ApiResult<Json<Value>> {
    need(&me, user::MEMORIES)?;
    let mid = s.change(|c| {
        let x = c.screen(&id)?;
        if x.memories.len() >= 50 {
            return Err("50 memories at most".into());
        }
        let m = Memory { id: new_id(), name: named(b.name.as_deref().unwrap_or(""))?, layout: x.layout.clone() };
        x.memory = Some(m.id.clone());
        x.memories.push(m.clone());
        Ok(m.id)
    })?;
    Ok(Json(json!({ "id": mid })))
}

async fn rename(
    State(s): State<Arc<App>>,
    me: User,
    Path((id, mid)): Path<(String, String)>,
    Json(b): Json<Name>,
) -> ApiResult<StatusCode> {
    need(&me, user::MEMORIES)?;
    s.change(|c| {
        let x = c.screen(&id)?;
        let m = x.memories.iter_mut().find(|m| m.id == mid).ok_or("this memory no longer exists")?;
        if let Some(n) = &b.name {
            m.name = named(n)?;
        }
        if b.replace {
            m.layout = x.layout.clone();
            x.memory = Some(mid.clone());
        }
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn forget(State(s): State<Arc<App>>, me: User, Path((id, mid)): Path<(String, String)>) -> ApiResult<StatusCode> {
    need(&me, user::MEMORIES)?;
    s.change(|c| {
        let x = c.screen(&id)?;
        x.memories.retain(|m| m.id != mid);
        x.memory.take_if(|m| *m == mid);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn recall(State(s): State<Arc<App>>, me: User, Path((id, mid)): Path<(String, String)>) -> ApiResult<StatusCode> {
    need(&me, user::RECALL)?;
    s.change(|c| {
        let x = c.screen(&id)?;
        // Par son id, ou par son nom (l'API).
        let find = |m: &&Memory| m.id == mid || m.name.eq_ignore_ascii_case(&mid);
        let m = x.memories.iter().find(find).cloned().ok_or("this memory no longer exists")?;
        x.show(m.layout, now_ms());
        x.memory = Some(m.id);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn image(State(s): State<Arc<App>>, me: User, b: Bytes) -> ApiResult<Json<Value>> {
    need(&me, user::EDIT)?;
    let id = blocking(move || images::save(&s.data_dir, &b)).await?.map_err(|e| bad(&e))?;
    Ok(Json(json!({ "id": id })))
}

async fn picture(State(s): State<Arc<App>>, _me: User, Path(id): Path<String>) -> ApiResult<Response> {
    let b = blocking(move || images::bytes(&s.data_dir, &id))
        .await?
        .ok_or((StatusCode::NOT_FOUND, "no such image".to_string()))?;
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=31536000, immutable")], b)
        .into_response())
}

/// La page Tally : les mélangeurs, les sources reliées, leur numéro et leur état.
async fn tally(State(s): State<Arc<App>>, me: User) -> ApiResult<Json<Value>> {
    need(&me, user::TALLY)?;
    let c = s.config();
    let mixers: Vec<Value> = c
        .mixers
        .iter()
        .map(|m| json!({ "id": m.id, "name": m.name, "port": m.port, "numbers": m.numbers, "state": s.tally.state(m) }))
        .collect();
    let sources: Vec<Value> = c
        .inputs
        .iter()
        .map(|i| {
            let own = s.feeds.get(&i.id).is_some_and(|f| f.source.read().unwrap().live.is_some());
            json!({ "key": i.source, "name": screen::name_of(&c, &s, &i.id), "own": own, "tally": s.tally.of(&i.source, &c.mixers) })
        })
        .collect();
    Ok(Json(json!({ "mixers": mixers, "sources": sources, "now": now_ms() })))
}

#[derive(Deserialize)]
struct MixerEdit {
    name: String,
    port: u16,
}

impl MixerEdit {
    fn check(&self, c: &Config, but: &str) -> Result<String, String> {
        if self.port < 1024 {
            return Err("give a port from 1024 to 65535".into());
        }
        if c.mixers.iter().any(|m| m.id != but && m.port == self.port) {
            return Err("this port is already used".into());
        }
        named(&self.name)
    }
}

async fn mixer(State(s): State<Arc<App>>, me: User, Json(b): Json<MixerEdit>) -> ApiResult<Json<Value>> {
    need(&me, user::TALLY)?;
    let id = s.change(|c| {
        let m = Mixer { id: new_id(), name: b.check(c, "")?, port: b.port, ..Mixer::default() };
        c.mixers.push(m.clone());
        Ok(m.id)
    })?;
    Ok(Json(json!({ "id": id })))
}

async fn mixer_edit(
    State(s): State<Arc<App>>,
    me: User,
    Path(id): Path<String>,
    Json(b): Json<MixerEdit>,
) -> ApiResult<StatusCode> {
    need(&me, user::TALLY)?;
    s.change(|c| {
        let name = b.check(c, &id)?;
        let m = c.mixers.iter_mut().find(|m| m.id == id).ok_or("this mixer no longer exists")?;
        (m.name, m.port) = (name, b.port);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mixer_remove(State(s): State<Arc<App>>, me: User, Path(id): Path<String>) -> ApiResult<StatusCode> {
    need(&me, user::TALLY)?;
    s.change(|c| {
        c.mixers.retain(|m| m.id != id);
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Number {
    source: String,
    number: Option<u16>,
}

async fn number(
    State(s): State<Arc<App>>,
    me: User,
    Path(id): Path<String>,
    Json(b): Json<Number>,
) -> ApiResult<StatusCode> {
    need(&me, user::TALLY)?;
    s.change(|c| {
        let m = c.mixers.iter_mut().find(|m| m.id == id).ok_or("this mixer no longer exists")?;
        match b.number {
            Some(n) => m.numbers.insert(b.source.clone(), n),
            None => m.numbers.remove(&b.source),
        };
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}
