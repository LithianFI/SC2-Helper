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
- Run `cd app && pnpm tauri dev`. Checks: `cargo test -q`, `cargo clippy -q --all-targets`, `pnpm check`.
- App worker thread (own Store) imports + watches via `WorkerEvent`s, emits `library-changed`.
  DB `<app data dir>/library.sqlite` (Linux: ~/.local/share/dev.sc2helper.app/), WAL mode.
- Pins: Tauri 2.x, TypeScript 6 (svelte-check lacks TS 7). Svelte 5 trims tag-edge whitespace: `{" vs "}`.
- Window min 1024×640; header title/tabs never shrink, status items ellipsize (7 tabs: status ~icon only).
  Overflow check: headless Chromium + scratch Vite config mocking Tauri; `optimizeDeps.exclude: ["svelte"]`.
- Done: parse, analysis, store/watch, list, game page, live (no second window: user decision), planned vs
  actual, economy + Trends, settings, pro library, Builds tab, opening tags, opponent DB, time range. Roadmap
  next: win-rate breakdowns + rating trend (`scaled_rating`, unverified) → army/trades.

## Opening tags (`sc2_analysis::opening_tags`, `openings.rs`)
- Both players tagged (user choice); `UnitLife.position` (map cells). Main = first town hall. Rules and
  thresholds documented in the module, from 70 own + 59 pro 1v1s. Proxy = production ≥70 from own main
  and nearer the enemy; rushes (cannon/bunker/spine/hatch) also ≤45 from the enemy main. Lone forward
  Pylons are not proxies (common pro warp-in Pylons). "One base" only if the game lasted past 4:00.
- Stored in `player_tags` (schema v6), rewritten on re-import. List shows opponent tags only (two columns
  overflow at 1024); own tags in the Opening filter and on the game page (from the re-read replay).

## Opponent database (`sc2-store/src/opponents.rs`, Opponents tab)
- Opponent = human on the other team in own `played` games ≥60 s, keyed by toon; team games count only
  when the setting includes them (`GameModes`, also for the live lookup; user decision). Notes/labels in
  `opponent_notes`/`opponent_labels` (schema v7) by toon, so re-imports keep them. No per-game manual
  tags, lookup shown not spoken (user decisions). Left 4v4s are "Undecided": counted in games, not W–L.
- Live: on game appear, `LiveGame::opponent()` (1v1) name → `opponents_named` (any name used, case-
  insensitive, clan prefix `<X>`/`[X]` stripped, owners' regions) → `knownOpponents` in LiveView.
  Whether the Client API name carries a clan tag is unverified.

## Reference (pro) replay library
- Tab is named "Reference" ("Pro" sounded like a paid tier: user); code keeps `ProPage`/`reference`.
  Shows each player's opening tags; Matchup + Opening filters must hold for the same player.
- Folders via `tauri-plugin-dialog`, setting `library.reference_folders` (newline-separated); recursive scan
  and watch; may not overlap own folders. Removing one deletes its games, not the files.
- `games.source` = own/reference (schema v5); reference games have empty `owner_toon` and a
  `reference:`-prefixed game_key, so a game in both places is kept twice. Game page shows player 1.
- Benchmarks: `list_reference_rows` (one GameRow per pro player); `trends.ts` `benchmark()` = median +
  25–75 % band per matchup, ≥5 games (user chose a band); Trends, tiles, "Compared with pros".
- Save as build: `draft_build` (estimated starts, ×N within 5 s, 6:00) → new `builds/<matchup>/<slug>.toml`; Protoss only.
- Builds tab: form editor (user choice; TOML comments lost on save). Save keeps the file name; overwrite/
  delete refuse ids outside `<matchup>/<file>.toml`. Empty unit/count = from the text (`buildEdit.ts`).
  Leaving the tab asks via `leaveDraft`; closing the window does not ask yet.

## Replay format facts (verified on 113 real replays, builds 97563/98310/98745)
- `s2protocol` 6.1.0 parses all of them (~10 ms each); unknown builds fall back to the 87702 decoder.
- 22.4 game loops per second. `GameLoop::from_seconds` rounds up (first loop where the clock shows it).
- `details.time_utc` is a Windows FILETIME of the replay *save* time (game end). `ext_datetime` is unset.
- Player id = 1-based position in details `player_list`; game-event `user_id` comes from the `PlayerSetup`
  event with that player id. Do NOT match `working_set_slot_id` to `PlayerSetup.slot_id` (wrong when observed).
- Names are SC2 markup: `&lt;Clan&gt;<sp/>Name`. Commands carry only a numeric ability id (Chrono = 724).
- Tracker stats every 160 loops from loop 1 (+ extras at end); supply already /4096; cap = provided, can exceed 200.
- Unit tag = (index << 18) | recycle. `UnitBorn.creator` = producer. `UnitDied` includes morphs/cancels (no killer).
- Warp-ins and structures appear as `UnitInit` (Started); trained units as `UnitBorn` (Produced).
- "Me" = toon handle (`region-S2-realm-id`), the profile folder name above `Replays/`.

## Analysis models (`sc2-analysis`, verified on 98 Protoss games)
- Supply block: first snapshot with used >= cap (< 200) to the next cap raise or unblocked snapshot (~7 s late).
- Chrono: each cast charged to the Nexus with most energy; Nexus starts with 50, 0.7875/s, max 200.
  0 unexplained casts out of 1375. Ability ids per build in `abilities.rs`.
- Probe gaps: training reconstructed backwards from each birth (12 s, ×1.5 under Chrono, 20 s windows),
  per finished Nexus while workers < `worker_target` (70). Gaps < 0.5 s dropped.

## Store
- `game_key` = end time + duration + sorted toons (copies stored once; revisit for the server).
- Bump `ANALYSIS_VERSION` when a metric changes → re-import. Kinds played/observed/no_opponent/vs_ai; only played in Trends.
- Settings keys `filter.include_team_games`, `filter.hidden_matchups`, `filter.recency` ("all"/"days:N";
  days only: Trends' Last 20/50 picks within it). Filtering is frontend-only (`filters.ts`). Games under 60 s (`MIN_GAME_DURATION`) are stored but not listed (user decision).
- Game page re-parses (`Store::game_file`, `parse_replay`); payload in `detail.rs`. Charts: uPlot.

## Client API / live (`sc2-live`, ureq without TLS)
- `:6119/game` works under Proton-GE; polled. Race "Prot"/"Terr"/"Zerg"/"random". Keeps the last game's
  players in menus; `/ui` `activeScreens` empty in game, `ScreenLoading/…` while loading.
- No toon or supply: "me" = name in `Store::player_names(owner)`, else the only human. Clock-timed cues, 1v1 only.
- Builds: `<data dir>/builds/<PvZ|PvT|PvP|PvR>/*.toml` (name, notes, [[steps]] time "m:ss", text, say,
  unit, count), re-read on every `list_builds`; example seeded only when `builds/` is missing. Picked
  build = setting `build.<matchup>`.
- Cues: `CueTracker` (each step once, `lead` s early, default 5, skips >3 s stale); `cues.rs` via `tts`
  (Linux: speech-dispatcher). Settings `cue.muted`, `cue.lead_seconds`.
- Planned vs actual: `check_build`; units/research start = finish − build time (`build_check.rs`, LotV
  5.0.x, no Chrono → "≈"). Matches only within 60 s of the plan, else "missed".

## Known debt / open items
- Placeholder icon. No navigation history; list scroll position is lost on return from a game page.
- Natural voice (Linux, no app code): `piper-tts-bin` (AUR), en_GB-alba-medium in `~/.local/share/piper/voices/`,
  `~/.config/speech-dispatcher/` (`modules/piper-generic.conf` → `paplay`); restart speech-dispatcher after changes.
- Spending quotient runs higher than the quoted 60–80 ladder norm, but pros score ~115–125 with the same
  formula, so it is shown as % of pros rather than recalibrated (user decision).
- Build-time table and drafted builds are Protoss only. Race names may be localized → `Race::Unknown`.
- Morphs (WarpGate, Lair…) stay out of build orders (user decision). Unit owner changes ignored.
- "Nexus idle" sums per-Nexus gaps (overlapping when several idle at once), as the list's metric does.
