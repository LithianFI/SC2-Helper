# sc2-helper project memory

## Goal
Help a Protoss player (and later teammates, on Windows and Linux) improve at SC2:
1. Build-order display with spoken cues, picked by matchup (auto via Client API).
2. Automatic local replay analysis and stats, benchmarked against pro replays.
3. Later: upload to a self-hosted server and compare stats across the team (separate app, much later).

## Architecture (agreed)
- Rust workspace, crates under `crates/`; Tauri 2 + Svelte 5/TS (pnpm) in `app/`, crate `sc2-helper-app`.
- `sc2-model` domain types; `sc2-parse` the only crate touching `s2protocol`; `sc2-analysis` metrics;
  `sc2-store` SQLite (rusqlite bundled, summaries only, timelines re-read from file); `sc2-library`
  discovery (incl. Wine/Proton prefixes), import, watcher (file emitted once its size is stable 1 s);
  `sc2-live` Client API + build files.
- Run `cd app && pnpm tauri dev`. Checks: `cargo test -q`, `cargo clippy -q --all-targets`, `pnpm check`.
- App worker thread (own Store connection) imports + watches, takes `WorkerEvent`s (new replay, reference
  folders changed) on one channel, emits `library-changed` (LibraryStatus).
  DB `<app data dir>/library.sqlite` (Linux: ~/.local/share/dev.sc2helper.app/), WAL mode.
- Version pins: Tauri 2.x and plugins 2.x (3.0 is alpha). TypeScript 6 (svelte-check lacks TS 7).
- Svelte 5 trims whitespace at tag edges: write separators as `{" vs "}`.
- Window min 1024×640 (all tabs + status fit); header title/tabs never shrink, status items ellipsize.
  Overflow check: headless Chromium + scratch Vite config mocking Tauri; `optimizeDeps.exclude: ["svelte"]`.
- Done: parse, analysis, store/watch, replay list, game page, live mode (no second window: user decision),
  planned vs actual, economy + Trends, settings, pro library (import, benchmarks, save as build),
  Builds tab. Next step not yet chosen.

## Pro replay library
- Folders via `tauri-plugin-dialog`, setting `library.reference_folders` (newline-separated); recursive scan
  and watch; may not overlap own folders. Removing one deletes its games, not the files.
- `games.source` = own/reference (schema v5); reference games have empty `owner_toon` and a
  `reference:`-prefixed game_key, so a game in both places is kept twice. Game page shows player 1.
- Benchmarks: `list_reference_rows` = pro games as GameRows, one per player; `trends.ts` `benchmark()` =
  pros' median + middle half (25–75 %) per matchup, ≥5 games. Dashed line + band on Trends (user chose
  a band over length-matched lines), tiles, and "Compared with pros" on own game pages.
- Save as build (game page): `sc2_analysis::draft_build` (estimated starts, same item within 5 s grouped
  ×N, cut-off default 6:00) → `sc2_live::save_new_build` writes `builds/<matchup>/<slug>.toml`, never
  overwriting. Protoss only until verified for other races (user decision). Matches the example build
  from Old Sun Temple (6) within ~1 s.
- Builds tab: form editor (user choice over raw TOML; hand-written comments are lost on save). Save keeps
  the file name (Live selection stays); `sc2_live::overwrite_build`/`delete_build` refuse ids outside
  `<matchup>/<file>.toml`. Empty unit/count = from the text (`NewBuildStep::edited`, `buildEdit.ts`).
  Leaving the tab drops unsaved edits without asking (only switching builds asks).

## Replay format facts (verified on 113 real replays, builds 97563/98310/98745)
- `s2protocol` 6.1.0 parses all of them (~10 ms each); unknown builds fall back to the 87702 decoder.
- 22.4 game loops per second. `GameLoop::from_seconds` rounds up (first loop where the clock shows it).
- `details.time_utc` is a Windows FILETIME of the replay *save* time (game end). `ext_datetime` is unset.
- Player id = 1-based position in details `player_list`; game-event `user_id` comes from the `PlayerSetup`
  event with that player id. Do NOT match `working_set_slot_id` to `PlayerSetup.slot_id` (wrong when observed).
- Names are SC2 markup: `&lt;Clan&gt;<sp/>Name`.
- Game-event commands carry only a numeric ability id. Chrono Boost = 724 (98310, 98745); per-build table.
- Tracker stats: a snapshot per player every 160 loops from loop 1, plus extra ones at game end. Supply
  already divided by 4096; supply cap is supply *provided* and can exceed 200.
- Unit tag = (index << 18) | recycle. `UnitBorn.creator` links Probes to their Nexus. `UnitDied` also
  covers morph-consumed units and cancels (`killed_by` = None).
- Warp-ins appear as `UnitInit` (Started); Gateway production as `UnitBorn` (Produced).
- Own replay folders also hold observed games and games with no opponent; excluded from personal stats.
- "Me" = toon handle (`region-S2-realm-id`), the profile folder name above `Replays/`.

## Analysis models (`sc2-analysis`, verified on 98 Protoss games)
- Supply block: from first snapshot with used >= cap (< 200) to the next exact cap raise or unblocked
  snapshot. Starts can be up to ~7 s late.
- Chrono: each cast charged to the Nexus with most energy; Nexus starts with 50, 0.7875/s, max 200.
  0 unexplained casts out of 1375. Ability ids per build in `abilities.rs`.
- Probe gaps: training reconstructed backwards from each birth (12 s, ×1.5 under Chrono, 20 s windows),
  per finished Nexus while workers < `worker_target` (70). Gaps < 0.5 s dropped.

## Store
- `game_key` = end time + duration + sorted toons, so copies are stored once (teammates' copies may
  differ by seconds; revisit for the server). `files` table skips unchanged files.
- Bump `sc2_analysis::ANALYSIS_VERSION` when a metric changes → stored games get re-imported.
- Kinds: played / observed / no_opponent / vs_ai (schema v4). Only `played` counts in Trends.
- Settings keys `filter.include_team_games`, `filter.hidden_matchups` (filtering is frontend-only,
  `filters.ts`). Games under 60 s (`MIN_GAME_DURATION`) are stored but not listed (user decision).
- Game page re-parses via `Store::game_file` + `sc2_library::parse_replay`; payload in `detail.rs`. Charts: uPlot.

## Client API / live (`sc2-live`, ureq without TLS)
- `http://localhost:6119/game` works under Proton-GE; polled. Race "Prot"/"Terr"/"Zerg"/"random".
- `/game` keeps the last game's players in menus; `/ui` `activeScreens` empty in game, `ScreenLoading/…`
  while loading; menus: `players` is `[]`.
- No toon or supply: "me" = name in `Store::player_names(owner)`, else the only human. Clock-timed cues, 1v1 only.
- Builds: `<data dir>/builds/<PvZ|PvT|PvP|PvR>/*.toml` (name, notes, [[steps]] time "m:ss", text, say,
  unit, count), re-read on every `list_builds`; example seeded only when `builds/` is missing. Picked
  build = setting `build.<matchup>`.
- Cues: `CueTracker` (each step once, `lead` s early, default 5, skips >3 s stale); `cues.rs` speaks via
  `tts`. Settings `cue.muted`, `cue.lead_seconds`. Linux needs the speech-dispatcher daemon.
- Planned vs actual: `check_build`; units/research start = finish − build time (`build_check.rs`, LotV
  5.0.x, no Chrono → "≈"). Matches only within 60 s of the plan, else "missed".

## Known debt / open items
- Placeholder icon; Wayland window shows a generic icon in dev mode.
- Natural voice (Linux, no app code): `piper-tts-bin` (AUR), voice en_GB-alba-medium in
  `~/.local/share/piper/voices/`, user config `~/.config/speech-dispatcher/` (speechd.conf +
  `modules/piper-generic.conf` → raw 22050 Hz to `paplay`; espeak-ng fallback). Restart speech-dispatcher after changes.
- Spending quotient runs higher than the quoted 60–80 ladder norm, but pros score ~115–125 with the same
  formula, so it is shown as % of pros rather than recalibrated (user decision).
- Build-time table and drafted builds are Protoss only. Race names may be localized → `Race::Unknown`.
- Morphs (`UnitTypeChange`: WarpGate, Lair…) not yet in build orders. Unit owner changes ignored.
- No in-app navigation history; list scroll position is lost on return from a game page.
- "Nexus idle" sums per-Nexus gaps (overlapping when several idle at once), as the list's metric does.
