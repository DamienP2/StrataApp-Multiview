//! Les sorties du Core que les écrans alimentent : le Core relie ses sorties aux canaux de Multiview
//! (un par écran, `/strata/outputs`), Multiview leur donne le flux de l'écran ; une sortie quittée
//! est rendue. Revu toutes les trois secondes contre ce que dit le Core.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Condvar, Mutex},
    time::Duration,
};

use serde_json::Value;

use crate::{model::Screen, screen, App};

#[derive(Default)]
pub struct Dests {
    started: Mutex<BTreeSet<String>>,
    wake: (Mutex<bool>, Condvar),
}

/// Les sorties voulues : leur id dans le Core, le flux à leur donner.
fn wanted(listed: &[Value], screens: &[Screen]) -> BTreeMap<String, String> {
    let of = |d: &Value| {
        let s = screens.iter().find(|s| d["channel"] == s.id.as_str())?;
        Some((d["id"].as_str()?.to_string(), screen::flow(&s.id)))
    };
    listed.iter().filter_map(of).collect()
}

impl Dests {
    /// Revoir maintenant.
    pub fn poke(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_all();
    }

    fn wait(&self) {
        let g = self.wake.0.lock().unwrap();
        let (mut g, _) = self.wake.1.wait_timeout_while(g, Duration::from_secs(3), |w| !*w).unwrap();
        *g = false;
    }

    fn review(&self, app: &App) {
        let listed = match app.core.destinations() {
            Ok(l) => l,
            Err(e) => return tracing::debug!("destinations of the Core: {e}"),
        };
        let want = wanted(&listed, &app.config().screens);
        let ours = format!("{}/", crate::core::app_id());
        for d in &listed {
            let (Some(id), src) = (d["id"].as_str(), d["source"].as_str().unwrap_or("")) else { continue };
            let mut started = self.started.lock().unwrap();
            let r = match want.get(id) {
                Some(flow) if flow == src && started.contains(id) => continue,
                Some(flow) => app.core.start(id, flow).map(|()| {
                    tracing::info!("{flow} sent to the output {id} of the Core");
                    started.insert(id.to_string());
                }),
                None if !src.is_empty() && (started.contains(id) || src.starts_with(&ours)) => {
                    app.core.stop(id).map(|()| {
                        tracing::info!("the output {id} of the Core given back");
                        started.remove(id);
                    })
                }
                None => continue,
            };
            if let Err(e) = r {
                tracing::warn!("WARN output {id}: {e}");
            }
        }
    }

    pub fn run(app: &App) {
        loop {
            app.dests.review(app);
            app.dests.wait();
        }
    }

    /// Toutes rendues (Multiview s'arrête).
    pub fn give_back(&self, app: &App) {
        for id in std::mem::take(&mut *self.started.lock().unwrap()) {
            let _ = app.core.stop(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_output_follows_its_screen() {
        let s = [Screen { id: "a1".into(), ..Screen::default() }];
        let l = [
            json!({ "id": "2110:x", "channel": "a1" }),
            json!({ "id": "2110:y", "channel": "gone" }),
            json!({ "id": "2110:z" }),
        ];
        assert_eq!(wanted(&l, &s), [("2110:x".to_string(), "multiview/a1".to_string())].into());
    }
}
