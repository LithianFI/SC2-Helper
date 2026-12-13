# sc2-helper project memory

## Goal
Help a Protoss player (and later teammates, on Windows and Linux) improve at SC2:
1. Build-order display with spoken cues, picked by matchup (auto via Client API).
2. Automatic local replay analysis and stats.
3. Later: upload to a self-hosted server and compare stats across the team.

## Architecture (agreed)
- Rust Cargo workspace, crates under `crates/`. Tauri 2 + Svelte/TS frontend (web-like UI wanted).
- `sc2-model`: domain types, no replay-format deps. `sc2-parse`: the only crate that touches `s2protocol`.
- `sc2-analysis`: metrics. `sc2-store`: SQLite (rusqlite bundled), summaries only; timelines re-read from file.
- `sc2-library`: discovery (incl. Wine/Proton prefixes), import (parse→analyse→store), watcher (notify,
  emits a file once its size is stable 1 s). The app should only need `sc2-library` + `sc2-store`.
- `app/`: Svelte 5 + Vite + TS frontend (pnpm); `app/src-tauri`: Tauri 2 crate `sc2-helper-app` (workspace member).
  Run: `cd app && pnpm tauri dev`. Checks: `pnpm check`, `cargo clippy --all-targets`.
  Backend: background worker thread with its own Store connection imports + watches, emits
  `library-changed` (LibraryStatus); UI reads via commands `list_games`, `library_status`.
  Worker takes `WorkerEvent`s (new replay, reference folders changed) on one channel.
- Svelte 5 trims whitespace at tag edges: write separators as `{" vs "}`.
  DB: `<app data dir>/library.sqlite` (Linux: ~/.local/share/dev.sc2helper.app/), WAL mode.
- Version pins: Tauri 2.x stable (3.0 is alpha). TypeScript 6 (svelte-check doesn't support TS 7.0 yet).
- Step plan: 1 model+parse ✅ → 2a timeline data in model ✅ → 2b analysis ✅ → 3 store + folder watch ✅ → 4 Tauri shell/replay list ✅ → 5 game page ✅ → 6 live mode ✅ (6a detection, 6b TOML builds, 6c spoken cues; no second window: the main app serves the second monitor (user decision)) (Client API poll, TOML build orders, TTS, second-monitor view) → 7 planned vs actual ✅ → 8 economy metrics + Trends tab ✅ → 9 settings ✅ → 10 pro replay library (10a import + Pro tab ✅, 10b benchmarks ✅, rest below). Team server = separate app, much later.

## Pro replay library (agreed plan; import, Pro tab, benchmarks done)
- Folders picked via `tauri-plugin-dialog`, kept in setting `library.reference_folders` (newline-separated);
  scanned recursively, watched; may not overlap own folders. Removing one deletes its games, not files.
- `games.source` = own/reference (schema v5); reference games have empty `owner_toon` and a
  `reference:`-prefixed game_key, so a game in both places is kept twice. Game page shows player 1.
- Uses: per-matchup pro averages on Trends (dashed line) and game page; SQ shown relative to pros
  (calibration); "build from pro game": pick player + cut-off (default 6:00, adjustable) → writes
  `builds/<matchup>/*.toml` with estimated starts, ×N grouping, unit/count, readable text.
- Benchmarks: `list_reference_rows` gives pro games as GameRows (one per player); `trends.ts`
  `benchmark()` = pros' median + middle half (25–75 %) per matchup, ≥5 games. Shown as dashed line +
  band on Trends (user preferred a band over length-matched lines), tiles, and game page panel (own games).
- Order: import + Pro tab ✅ → benchmarks + SQ ✅ → build from pro game → Builds tab (list all
  builds, edit them in the app; agreed 2026-12-13); commit each.

## Replay format facts (verified on 113 real replays, builds 97563/98310/98745)
- `s2protocol` 6.1.0 parses all of them (~10 ms each); unknown builds fall back to the 87702 decoder.
- Time: 22.4 game loops per second. `GameLoop::from_seconds` rounds up (first loop where the clock shows that second).
- `details.time_utc` is a Windows FILETIME of the replay *save* time (game end), not the start. `ext_datetime` is unset.
- Player id = 1-based position in details `player_list`; game-event `user_id` comes from the `PlayerSetup`
  event with that player id. Do NOT match `working_set_slot_id` to `PlayerSetup.slot_id`: wrong in observed games.
- Names are SC2 markup: `&lt;Clan&gt;<sp/>Name`.
- Game-event commands carry only a numeric ability id (names empty). Chrono Boost = 724 (same in 98310 and 98745); needs a per-build table.
- Tracker stats: one snapshot per player every 160 loops from loop 1, plus extra (possibly duplicate)
  ones at game end. Supply is already divided by 4096 (integer, Zerg halves rounded down);
  supply cap is supply *provided* and can exceed 200.
- Unit tag = (index << 18) | recycle, shared by tracker and game events. `UnitBorn.creator` links
  Probes to their Nexus. `UnitDied` also covers morph-consumed units and cancels (`killed_by` = None).
- Warp-ins appear as `UnitInit` (Started); Gateway production as `UnitBorn` (Produced).
- The user's own replays folder also holds games they observed (they're not in the player list) and
  games with no opponent (matchup "Pv"). Both must be excluded from personal stats.
- Identify "me" by toon handle (`region-S2-realm-id`), which is the profile folder name above `Replays/`.

## Analysis models (`sc2-analysis`, verified on 98 Protoss games)
- Supply block: starts at first snapshot with used >= cap (< 200), ends at the next exact cap raise
  (supply structure finished) or the next unblocked snapshot. Starts can be up to ~7 s late.
- Chrono: each cast charged to the Nexus with most energy; Nexus starts with 50, 0.7875/s, max 200.
  0 unexplained casts out of 1375, so the model is consistent. Ability ids per build in `abilities.rs`.
- Probe gaps: training reconstructed backwards from each birth (12 s, ×1.5 under Chrono, 20 s windows),
  counted per finished Nexus while workers < `worker_target` (default 70). Gaps < 0.5 s dropped.
- No worker benchmark curve yet: we need a source (pro replays or teammates' games).

## Store
- Game identity `game_key` = end time + duration + sorted player toons, so copies are stored once.
  (Teammates' POV copies may differ in end time by seconds; revisit for the server.)
- `files` table remembers every file (size, mtime, analysis version, error) to skip unchanged ones.
- Bump `sc2_analysis::ANALYSIS_VERSION` when a metric changes → stored games get re-imported.
- Game kinds: played / observed (owner not a player) / no_opponent (all players on owner's team) /
  vs_ai (an opponent is the AI; schema v4 reclassified old rows). Only `played` counts in Trends.
- Settings tab: game filters (team games off by default; hidden 1v1 matchups stored, so new ones show).
  Store keys `filter.include_team_games`, `filter.hidden_matchups`. Filtering is frontend-only (`filters.ts`).
- Games under 60 s (`sc2_store::MIN_GAME_DURATION`) are stored but left out of `Store::games` (user decision).
- Game page: `game_detail` command re-parses via `Store::game_file` (id → path + owner) and
  `sc2_library::parse_replay`; payload built in `app/src-tauri/src/detail.rs`. Charts: uPlot (`TimeChart.svelte`).

## Client API / live (`sc2-live`, ureq without TLS)
- `http://localhost:6119/game` works under Proton-GE; it must be polled. Race is "Prot"/"Terr"/"Zerg"/"random".
- `/game` keeps the previous game's players while in menus; `/ui` `activeScreens` is empty in game,
  contains `ScreenLoading/ScreenLoading` while loading. Menus: `players` is `[]`.
- Only names and race are given, no toon or supply: "me" = name matching `Store::player_names(owner)`,
  else the only human (vs AI). Build cues can only be timed by clock. 1v1 builds only (user decision).
- Builds: `<data dir>/builds/<PvZ|PvT|PvP|PvR>/*.toml` (name, notes, [[steps]] time "m:ss", text, say),
  re-read on every `list_builds`; example seeded only when `builds/` is missing. Chosen build per matchup
  = store setting `build.<matchup>` (settings table, schema v2). Step progress is computed in the frontend. Verified in a real PvZ vs AI game; pausing works (clock stops).
- Cues: `sc2_live::CueTracker` (each step once, `lead` s early, default 5, skips cues >3 s stale);
  app `cues.rs` speaks via `tts` from the poller thread. Settings `cue.muted`, `cue.lead_seconds`.
  Linux needs the speech-dispatcher daemon (package `speech-dispatcher`; `libspeechd` alone is not enough).
- Planned vs actual: `sc2_analysis::check_build`. Build steps have optional `unit`/`count` (else text, with a
  `×3`/`x3` suffix as count). Trained units/research: start = finish − build time (table in
  `build_check.rs`, LotV 5.0.x, no Chrono → shown "≈"). Matches only within 60 s of the plan, else "missed".
  Verified: example build vs its source game (Old Sun Temple (6)) matches every step within 1 s.
- App: `live.rs` polls every 1 s on its own thread, emits `live-changed` (LiveView) on change; Live tab.

## Known debt / open items
- Placeholder icon; Wayland window shows a generic icon in dev mode.
- Natural voice (Linux, option A, no app code): `piper-tts-bin` (AUR) + voice en_GB-alba-medium in
  `~/.local/share/piper/voices/`, user config `~/.config/speech-dispatcher/` (copied speechd.conf +
  `modules/piper-generic.conf`, piping raw 22050 Hz audio to `paplay`; espeak-ng kept as fallback).
  Restart speech-dispatcher (and the app) after changing it. Option B (app renders clips itself) only if needed.
- Spending quotient: our scale runs higher than the quoted 60–80 ladder norm, but pros score ~115–125 PvZ/PvT
  with the same formula, so it is shown as % of pros rather than recalibrated (user decision).
- Race names in replays may be localized on non-English clients → `Race::Unknown`.
- Morphs (`UnitTypeChange`: WarpGate, Lair, etc.) are in `UnitLife::type_changes` but not yet in build orders.
- Unit owner changes (Neural Parasite etc.) are ignored.
- Game page: no in-app navigation history (state in `App.svelte`); list scroll position is lost on return.
- "Nexus idle" sums per-Nexus gaps (overlapping when several Nexuses idle at once), as the list's metric does.
