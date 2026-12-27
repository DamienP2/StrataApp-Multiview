# Strata Multiview

Un plugin de Strata : des écrans de contrôle composés de toutes les sources du serveur (2110, SDI,
NDI, IP, sorties d'Air, de Graphics…), envoyés vers les sorties du Core et visibles dans la page.

## Écrans

- L'image qui sort, en direct. Une case choisie : sa source, son format, **Écouter**, **Agrandir**.
- **Mémoires** : la disposition et les sources, rappelées d'un clic (clic droit : renommer,
  remplacer, supprimer).
- **Alarmes** des sources à l'écran : pas de signal, image noire, image figée, silence. Le bandeau de
  la source devient l'alarme ; elle sonne dans la page jusqu'à ce que quelqu'un l'acquitte (la cloche
  coupe le son de cette page seulement).
- **Son dans la sortie** : celui d'une source, en stéréo, sort avec l'écran (`multiview/<écran>/audio`).

## Alarmes

- **En cours**, **Historique** (30 jours, 5000 au plus) et **Réglages** : au bout de combien de temps
  chaque alarme vient (d'office 1,5 s, 3 s, 10 s et 20 s), ou jamais ; par défaut, et par source.
- **Prévenir** : le Core envoie l'alarme (e-mail, webhook, SNMP), selon *Surveillance › Envoi des
  alertes*. La perte d'une entrée SDI ou IP, le Core la signale déjà lui-même.
- Mires et flux de plugins : seulement ce qui est réglé pour eux (une mire : sa perte aussi).

## Modifier

- Glisser une source ou un élément (horloge, compte à rebours, conducteur Air, texte, logo, niveaux,
  alarmes) ; déplacer, agrandir, aligner ; `Maj` : plusieurs ; flèches, `Suppr`, `Ctrl+Z` .
- 20 formats tout prêts : *Régie finale*, *Bureau*, *Chaînes*, puis les autres, dont trois verticaux.
- Chaque case : nom, tally (voyant, bandeau, cadre), niveaux (2, 4 ou 8 canaux, de −50 à 0 dBFS),
  loudness (3 s ; d'office seulement à l'antenne), format, timecode,
  zones sûres, croix, alarmes. Rien de choisi : les réglages de toutes les cases.
- Rien ne change à l'antenne avant **Mettre à l'écran**.

- **Conducteur Air** : ce qui passe, ce qui en reste, puis les suivants avec leur heure et leur durée
  (Air ≥ 0.5.48) ; sur une ligne quand l'élément est large et bas.

## Dans le Core

- **Routage** : les sources entrent par le port **+**, chaque écran est un canal, vers autant de
  sorties qu'on veut. Formats : 1080i50, 1080p50, 2160p50, 1080p50 vertical (tourné d'un quart de tour
  à droite, pour un moniteur debout).
- **Réglages › Multiview › Tally** : Air et Graphics sont suivis tout seuls (Core ≥ 0.5.218). Un
  mélangeur (Kairos…) envoie du TSL 3.1 ou 5.0, en UDP ou TCP, vers le port choisi ; chaque source y a
  son numéro.
- **Droits** : *Accès*, *Rappeler une mémoire et changer une source*, *Composer les écrans*.
- **API** : rappeler une mémoire, changer une source, relancer un compte à rebours.

## Limites

16 écrans, 80 éléments par écran.

## Sous le capot

```sh
cd web && npm ci && npm run build && cd ..
cargo test
STRATA_MULTIVIEW_DEV=1 STRATA_CORE_URL=http://127.0.0.1:8080 cargo run   # http://127.0.0.1:8109
```

Polices de l'image : Inter et JetBrains Mono (SIL Open Font License 1.1).
