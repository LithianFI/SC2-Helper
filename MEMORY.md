# sc2-helper project memory

## Goal
Help a Protoss player (and later teammates, on Windows and Linux) improve at SC2:
1. Build-order display with spoken cues, picked by matchup (auto via Client API).
2. Automatic local replay analysis and stats, benchmarked against pro replays.
3. Later: upload to a self-hosted server and compare stats across the team (separate app, much later).

## Architecture (agreed)
- Rust workspace, crates under `crates/`; Tauri 2 + Svelte 5/TS (pnpm) in `app/`, crate `sc2-helper-app`.
- `sc2-model` types; `sc2-parse` (only user of `s2protocol`); `sc2-analysis`; `sc2-store` SQLite (summaries
  only); `sc2-library` discovery (Wine/Proton too), import, watcher (stable 1 s); `sc2-live` Client API + builds.
- Run `cd app && pnpm tauri dev`. Checks: `cargo test -q`, `cargo clippy -q --all-targets`, `cargo fmt`, `pnpm check`.
- App worker thread (own Store) imports + watches via `WorkerEvent`s, emits `library-changed`.
  DB `<app data dir>/library.sqlite` (Linux: ~/.local/share/dev.sc2helper.app/), WAL mode.
- Pins: Tauri 2.x, TypeScript 6 (svelte-check lacks TS 7). Svelte 5 trims tag-edge whitespace: `{" vs "}`.
- Styling: colour roles only in `app.css` `:root` (no raw colours in components; charts read them via
  `theme.ts` getters); shared `.muted/.win/.loss/.warn/.error/.num/.chip/.heading/.data-table/tr.clickable`;
  buttons `.primary` (one per area) / `.danger` / `.icon` (+aria-label). `app.css` is imported first in `main.ts`.
- Errors: `describeFailure("Could not …", error)` + `<ErrorNote>` (plain summary, raw detail small); no raw `String(error)` in the UI.
- A game page opens inside the tab that opened it (App `openGames`, ProPage its own); Back returns there.
- Window min 1024×640; tabs never shrink, status ellipsizes. Overflow check: headless Chromium + scratch
  Vite config mocking Tauri (`optimizeDeps.exclude: ["svelte"]`).
- Done: parse, analysis, store/watch, list, game page, live (no second window: user decision), planned vs
  actual, economy + Trends, settings, pro library, Builds tab, opening tags, opponent DB, time range,
  T/Z build times + drafts, inject uptime, Windows installer CI (`v*` tag → draft release). Next: win-rate
  breakdowns + rating trend (`scaled_rating`, unverified) → army/trades.

## Opening tags (`sc2_analysis::opening_tags`, `openings.rs`)
- Both players tagged (user choice); `UnitLife.position` (map cells). Main = first town hall. Rules and
  thresholds documented in the module, from 70 own + 59 pro 1v1s. Proxy = production ≥70 from own main
  and nearer the enemy; rushes (cannon/bunker/spine/hatch) also ≤45 from the enemy main. Lone forward
  Pylons are not proxies (common pro warp-in Pylons). "One base" only if the game lasted past 4:00.
- Stored in `player_tags` (schema v6), rewritten on re-import. List shows opponent tags only (two columns
  overflow at 1024); own tags in the Opening filter and on the game page (from the re-read replay).

## Opponent database (`sc2-store/src/opponents.rs`, Opponents tab)
- Opponent = human on the other team in own `played` games ≥60 s, by toon; team games only per setting
  (`GameModes`, live lookup too). Notes/labels by toon (schema v7) survive re-imports. No per-game tags,
  lookup shown not spoken (user decisions). Left 4v4s are "Undecided": counted in games, not W–L.
- Live: `LiveGame::opponent()` (1v1) name → `opponents_named` (any name, case-insensitive, `<X>`/`[X]`
  clan prefix stripped, owners' regions) → `knownOpponents`. Client API clan tag in name: unverified.

## Reference (pro) replay library
- Tab is named "Reference" ("Pro" sounded like a paid tier: user); code keeps `ProPage`/`reference`.
  Shows each player's opening tags; Matchup + Opening filters must hold for the same player.
- Setting `library.reference_folders` (newline-separated); recursive scan + watch; no overlap with own folders;
  removing one deletes its games, not files. `games.source` own/reference (v5); reference games: empty
  `owner_toon`, `reference:` game_key prefix (a game in both is kept twice). Game page shows player 1.
- Benchmarks: `list_reference_rows` (one GameRow per pro player); `trends.ts` `benchmark()` = median +
  25–75 % band per matchup, ≥5 games (user chose a band); Trends, tiles, "Compared with pros".
- Save as build: `draft_build` (estimated starts, ×N within 5 s, 6:00) → new `builds/<matchup>/<slug>.toml`; any race.
- Builds tab: form editor (user choice; TOML comments lost on save); ids confined to `<matchup>/<file>.toml`.
  Empty unit/count = from the text (`buildEdit.ts`). Leaving the tab asks; closing the window does not yet.

## Replay format facts (verified on 113 real replays, builds 97563/98310/98745)
- `s2protocol` 6.1.0 parses all of them (~10 ms each); unknown builds fall back to the 87702 decoder.
- 22.4 game loops per second. `GameLoop::from_seconds` rounds up (first loop where the clock shows it).
- `details.time_utc` is a Windows FILETIME of the replay *save* time (game end). `ext_datetime` is unset.
- Player id = 1-based position in details `player_list`; game-event `user_id` comes from the `PlayerSetup`
  event with that player id. Do NOT match `working_set_slot_id` to `PlayerSetup.slot_id` (wrong when observed).
- Names are SC2 markup: `&lt;Clan&gt;<sp/>Name`. Commands carry only a numeric ability id (Chrono = 724).
- Tracker stats every 160 loops from loop 1; supply already /4096; cap can exceed 200. Unit tag =
  (index << 18) | recycle. `UnitBorn.creator` = producer. `UnitDied` includes morphs/cancels (no killer).
- Warp-ins, structures, add-ons appear as `UnitInit` (Started); trained units as `UnitBorn` (Produced).
  Morphs are only `UnitTypeChange`, at the finish (`CommandCenter→OrbitalCommand`, `X→BanelingCocoon→Baneling`).
- Larvae's `creator` is their Hatchery; an inject pops 3 larvae at once 29 s after the cast. Injects often have
  no command (autocast, presumably), so commands undercount (1436 vs 1878 larva-groups on 75 players).
- "Me" = toon handle (`region-S2-realm-id`), the profile folder name above `Replays/`.

## Analysis models (`sc2-analysis`)
- Supply block: first snapshot with used >= cap (< 200) to the next cap raise or unblocked snapshot (~7 s late).
- Chrono: cast charged to the Nexus with most energy (50 start, 0.7875/s, max 200); 0/1375 unexplained.
- Inject uptime (`inject.rs`): larva groups → [pop − 29 s, pop] per Hatchery, from first Queen, first 10 min
  only (user choice: late game skews it). Schema v8 columns `inject_*`; list column "Chrono / inject".
- Probe gaps: training reconstructed backwards from each birth (12 s, ×1.5 under Chrono, 20 s windows),
  per finished Nexus while workers < `worker_target` (70). Gaps < 0.5 s dropped.

## Store
- `game_key` = end time + duration + sorted toons (copies stored once; revisit for the server).
- Bump `ANALYSIS_VERSION` when a metric changes → re-import. Kinds played/observed/no_opponent/vs_ai; only played in Trends.
- Settings keys `filter.include_team_games`, `filter.hidden_matchups`, `filter.recency` ("all"/"days:N";
  days only: Trends' Last 20/50 picks within it). Filtering is frontend-only (`filters.ts`). Games under 60 s (`MIN_GAME_DURATION`) are stored but not listed (user decision).
- Game page re-parses (`Store::game_file`, `parse_replay`); payload in `detail.rs`. Charts: uPlot.

## Client API / live (`sc2-live`, ureq without TLS)
- `:6119/game` works under Proton-GE; polled. Keeps the last game's players in menus; `/ui`
  `activeScreens` empty in game, `ScreenLoading/…` while loading.
- No toon or supply: "me" = name in `Store::player_names(owner)`, else the only human. Clock-timed cues, 1v1 only.
- Builds: `<data dir>/builds/<PvZ|PvT|PvP|PvR>/*.toml` (name, notes, [[steps]] time "m:ss", text, say,
  unit, count), re-read on every `list_builds`; example seeded only when `builds/` is missing. Picked
  build = setting `build.<matchup>`.
- Cues: `CueTracker` (each step once, `lead` s early, default 5, skips >3 s stale); `cues.rs` via `tts`
  (Linux: speech-dispatcher). Settings `cue.muted`, `cue.lead_seconds`.
- Planned vs actual: `check_build`; units/morphs/research start = finish − build time (`build_times.rs`;
  T/Z measured on 175 replays, no Chrono → "≈"). Matches only within 60 s of the plan, else "missed".
  `DISPLAY_NAMES` map odd replay names (`zerglingmovementspeed` = Metabolic Boost); plans may use either.

## Known debt / open items
- Placeholder icon. No navigation history; list scroll lost on return from a game page.
- Natural voice (Linux, no app code): `piper-tts-bin` (AUR) + speech-dispatcher `modules/piper-generic.conf`.
- Spending quotient shown as % of pros, not recalibrated (ours runs high; pros ~115–125; user decision).
- Protoss times re-measured 2026-12-14 (Stalker 27, Observer 18, Forge 121/145/168); Sentry 23, Shadow
  Stride 100, Tectonic Destabilizers 100 confirmed by the user (too rare to measure).
  Race names may be localized → `Race::Unknown`. Zergling pairs count as 2 in drafts.
- Finished morphs (Orbital/PF/Lair/Hive/Greater Spire/Baneling/Ravager/Lurker/Brood Lord/Overseer) are build
  steps (user approved 2026-12-14, replacing "morphs stay out"); WarpGate, lift-off, siege stay out.
- A running `pnpm tauri dev` rebuilds on every edit and migrates/re-imports the real library mid-change.
- "Nexus idle" sums per-Nexus gaps (overlapping when several idle at once), as the list's metric does.
