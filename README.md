# Strata Multiview

Un plugin de Strata : des écrans de contrôle composés de toutes les sources du serveur (2110, SDI,
NDI, IP, sorties d'Air, de Graphics…), envoyés vers les sorties du Core et visibles dans la page.

## Écrans

- L'image qui sort, en direct. Une case choisie : sa source, son format, **Écouter**, **Agrandir**.
- **Mémoires** : la disposition et les sources, rappelées d'un clic (clic droit : renommer,
  remplacer, supprimer).
- **Sorties** : celles du Core qui envoient cet écran, leur état, l'adresse des sorties HTML5 et HLS
  (Core ≥ 0.5.220). Les créer et les relier se fait dans le Core.
- **Alarmes** des sources à l'écran : pas de signal, image noire, image figée, silence, voie gauche ou
  droite absente, trop fort, loudness. Le bandeau de
  la source devient l'alarme ; elle sonne dans la page jusqu'à ce que quelqu'un l'acquitte (la cloche
  coupe le son de cette page seulement).
- **Son dans la sortie** : celui d'une source, en stéréo, sort avec l'écran (`multiview/<écran>/audio`).

## Alarmes

- **En cours**, **Historique** (30 jours, 5000 au plus) et **Réglages** : au bout de combien de temps
  chaque alarme vient (d'office 1,5 s, 3 s, 10 s et 20 s), ou jamais ; par défaut, et par source.
- Son : **Voie absente** (une des deux premières voies muette, l'autre non ; 30 s), **Trop fort** (crête
  au-dessus de −1 dBFS, tenue 10 s), **Loudness** (celle d'une minute, sans ses silences, trop loin de
  −23 LUFS ; *Jamais* d'office).
- **Prévenir** : le Core envoie l'alarme (e-mail, webhook, SNMP), selon *Surveillance › Envoi des
  alertes*. La perte d'une entrée SDI ou IP, le Core la signale déjà lui-même.
- Mires et flux de plugins : seulement ce qui est réglé pour eux (une mire : sa perte aussi).

## Modifier

- Glisser une source ou un élément (place libre, horloge, compte à rebours, conducteur Air, texte,
  image, niveaux, alarmes, source en alarme) ; déplacer, agrandir, aligner ; `Maj` : plusieurs ; flèches, `Suppr`, `Ctrl+Z`.
- `Suppr` sur une source la retire et laisse sa place **Libre** ; encore `Suppr` : la place aussi.
- 20 formats tout prêts : *Régie finale*, *Bureau*, *Chaînes*, puis les autres, dont trois verticaux.
- Chaque case : nom, tally (voyant, bandeau, cadre), niveaux (2, 4 ou 8 canaux, de −50 à 0 dBFS),
  loudness (3 s ; d'office seulement à l'antenne), format, timecode,
  zones sûres, croix, alarmes. Rien de choisi : les réglages de toutes les cases.
- Rien ne change à l'antenne avant **Mettre à l'écran**.

- **Source en alarme** : la source qui a un problème, en grand ; plusieurs : tour à tour (5 s) ou la
  dernière. Acquittée, elle s'en va. Sans alarme : rien, ou une source choisie.
- **Niveaux** : 2, 4 ou 8 canaux, échelle, loudness, nom. Les vumètres sont ceux de Probe : la crête des
  40 dernières ms, sans redescente, et la plus haute tenue 2 s.
- **Conducteur Air** : ce qui passe, ce qui en reste, puis les suivants avec leur heure et leur durée
  (Air ≥ 0.5.48) ; sur une ligne quand l'élément est large et bas.

## Dans le Core

- **Routage** : les sources entrent par le port **+**, chaque écran est un canal, vers autant de
  sorties qu'on veut. Formats : 1080i50, 1080p50, 2160p50, 1080p50 vertical (tourné d'un quart de tour
  à droite, pour un moniteur debout).
- **Réglages › Multiview › Tally** : Air et Graphics sont suivis tout seuls (Core ≥ 0.5.218). Un
  mélangeur (Kairos…) envoie du TSL 3.1 ou 5.0, en UDP ou TCP, vers le port choisi ; chaque source y a
  son numéro.
- **Droits** : un par geste (`src/user.rs`) : rappeler une mémoire, changer une source, choisir le son,
  lancer les chronos ; acquitter et régler les alarmes ; modifier un écran, ses mémoires, créer et
  supprimer des écrans, régler le tally.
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
