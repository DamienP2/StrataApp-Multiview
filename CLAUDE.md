# Strata Multiview

Compose des écrans de contrôle avec les flux du Core (MXL), les écrit en MXL, les montre dans la page.
Plugin du Core (contrat : `StrataCore/docs/APPLIS.md`). Rust (axum) + React (`web/`, @strata/ui).
Textes et commits en français. Tout ce qui entre et sort se relie dans le Routage du Core.

- `src/model.rs` : `config.json` (écrans, mémoires, entrées, mélangeurs). Les cases portent l'id de
  l'entrée, tiré de la clé de la source : reliée de nouveau, elle retrouve ses cases.
- `src/feeds.rs` : un fil par source (image réduite, niveaux, LUFS, défauts). `src/screen.rs` : un fil
  par écran, qui compose (`compose.rs`, `scale.rs`, `paint.rs`) et écrit `multiview/<écran>`.
- `src/alarms.rs` : les alarmes, leur historique (`alarms.json`), ce qui en est dit au Core.
  `src/sound.rs` : le son qui sort avec un écran.
- `src/tally.rs` : TSL 3.1 / 5.0, et ce que disent Air et Graphics (`live` de `/api/sources`).
- `src/live.rs` : WebSocket de la page ; n'envoie que ce qu'elle montre, au rythme où elle dessine.
- `src/strata.rs` : contrat du Core ; `src/dests.rs` : ses sorties ; `src/api.rs` : l'API.
- `web/src/mosaic.tsx` dessine dans l'éditeur la même chose que `src/compose.rs` : changer les deux.
- `vendor/strata-mxl` : copie du crate du Core (son `Cargo.toml` dit de quel commit).

## Essais

- `cargo fmt --check`, `cargo clippy --release --all-targets -- -D warnings`, `cargo test --release`.
- Web : `cd web && npm run build`.
- Release : Actions › Release (`workflow_dispatch`, `inputs[version]`).
