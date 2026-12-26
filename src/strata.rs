//! Ce que Multiview dit au Core (`docs/APPLIS.md` du Core) : ses entrées (une par source reliée),
//! ses canaux (un par écran), sa page de réglages ; et ce que le Core lui dit : quelque chose a
//! changé.
use axum::{
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::{admin, bad, screen, user::User, ApiResult, App};

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/strata/access", get(access))
        .route("/strata/settings", get(settings))
        .route("/strata/changed", post(changed))
        .route("/strata/inputs", get(inputs).post(link))
        .route("/strata/inputs/{id}", put(relink).delete(unlink))
        .route("/strata/outputs", get(outputs))
}

async fn access() -> Json<Value> {
    Json(json!({ "access": true }))
}

async fn settings(me: User) -> ApiResult<Json<Value>> {
    admin(&me)?;
    Ok(Json(
        json!({ "sections": [{ "id": "tally", "name": "Tally", "icon": "radio", "page": "/tally?embed=1", "cards": [] }] }),
    ))
}

async fn changed(State(s): State<Arc<App>>) -> StatusCode {
    s.poke();
    s.dests.poke();
    StatusCode::NO_CONTENT
}

async fn inputs(State(s): State<Arc<App>>, me: User) -> ApiResult<Json<Value>> {
    admin(&me)?;
    let c = s.config();
    let l: Vec<Value> = c
        .inputs
        .iter()
        .map(|i| json!({ "id": i.id, "name": screen::name_of(&c, &s, &i.id), "source": i.source, "kinds": [] }))
        .collect();
    Ok(Json(json!({ "inputs": l })))
}

#[derive(Deserialize)]
struct Pick {
    #[serde(default)]
    source: String,
}

async fn link(State(s): State<Arc<App>>, me: User, Json(b): Json<Pick>) -> ApiResult<Json<Value>> {
    admin(&me)?;
    if b.source.is_empty() || b.source.len() > 300 {
        return Err(bad("this source does not exist"));
    }
    let id = s.change(|c| Ok(c.link(&b.source)))?;
    s.poke();
    Ok(Json(json!({ "id": id })))
}

/// La source d'une entrée : les écrans où elle est la suivent.
async fn relink(
    State(s): State<Arc<App>>,
    me: User,
    Path(id): Path<String>,
    Json(b): Json<Pick>,
) -> ApiResult<StatusCode> {
    admin(&me)?;
    s.change(|c| {
        if b.source.is_empty() {
            c.inputs.retain(|i| i.id != id);
            return Ok(());
        }
        if c.inputs.iter().any(|i| i.source == b.source && i.id != id) {
            return Err("this source is already connected".into());
        }
        let i = c.inputs.iter_mut().find(|i| i.id == id).ok_or("this input no longer exists")?;
        (i.source, i.name) = (b.source.clone(), String::new());
        Ok(())
    })?;
    s.poke();
    Ok(StatusCode::NO_CONTENT)
}

async fn unlink(State(s): State<Arc<App>>, me: User, Path(id): Path<String>) -> ApiResult<StatusCode> {
    admin(&me)?;
    s.change(|c| {
        c.inputs.retain(|i| i.id != id);
        Ok(())
    })?;
    s.poke();
    Ok(StatusCode::NO_CONTENT)
}

/// Un canal par écran, sur autant de sorties qu'on veut.
async fn outputs(State(s): State<Arc<App>>) -> Json<Value> {
    let l: Vec<Value> = s
        .config()
        .screens
        .iter()
        .map(|x| json!({ "id": x.id, "name": x.name, "many": true, "flow": screen::flow(&x.id) }))
        .collect();
    Json(json!({ "channels": l }))
}
