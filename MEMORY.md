# sc2-helper project memory

## Goal
Help a Protoss player (and later teammates, Windows + Linux) improve at SC2: build orders with spoken cues by
matchup (auto via Client API); local replay stats benchmarked against pros; much later a self-hosted team server
(separate app).

## Architecture and conventions
- Rust workspace `crates/`: `sc2-model`, `sc2-parse` (only `s2protocol` user), `sc2-analysis`, `sc2-store` (SQLite,
  summaries only), `sc2-library` (discovery incl. Wine/Proton, import, watcher), `sc2-live` (Client API, builds).
  Tauri 2 + Svelte 5/TS (pnpm) in `app/`. Pins: Tauri 2.x, TypeScript 6 (svelte-check lacks TS 7).
- Checks: `cargo test -q`, `cargo clippy -q --all-targets`, `cargo fmt --check` (clean), `pnpm check`.
  No serde_json in the app crate.
- `CHANGELOG.md` (Keep a Changelog, user-facing wording): add each change under `[Unreleased]` as made (user).
- Worker thread (own Store) imports + watches, emits `library-changed`; import reads on all-but-2 threads, saves on
  the worker. UI reloads lists only when `gamesVersion` moves (≤ every 15 s during imports; 8k games freeze ~1.7 s:
  incremental rows if the user notices). DB `<app data>/library.sqlite` (Linux ~/.local/share/dev.sc2helper.app/), WAL.
- A running `pnpm tauri dev` rebuilds on every edit and migrates/re-imports the real library mid-change.
- Bump `ANALYSIS_VERSION` when a stored metric changes (→ re-import). Game page re-parses the replay
  (`detail.rs`), so page-only data needs no re-import.
- UI: colours/spacing only as `app.css` roles (canvas via `theme.ts`), shared classes there; errors via
  `describeFailure` + `<ErrorNote>`. Sticky parts offset by `--header-height`; sub-views use `.tab-strip`.
  Svelte 5 trims tag-edge whitespace: `{" vs "}`. Window 1440×900, min 1280×720 (user; 1080p at 125 %).
- Layout check: headless Chromium (`~/.cache/ms-playwright/chromium-*`) on a scratch Vite build aliasing
  `@tauri-apps/api/*` to mocks, `node_modules` symlinked. App screenshots: ask the user.

## UI decisions (user)
- Tabs: Live first, Recent, Games (list only), My stats (code `TrendsPage`), Opponents, Benchmarks (code `ProPage`;
  "Pro" sounded paid), Builds, Settings last. A game page opens inside its tab; Back returns there.
- Live never shows a game page (must stay ready); its latest-game card (vs own previous 20 in matchup, ≥5, not
  pros) opens games on Recent. Live stays in the main window; the overlay is the only second window.
- Recent: session card, last 5 side by side, review queue = 5 worst losses of last 30 (severity past pros' band,
  else fallback limits; `flags.ts`). No "reviewed" mark yet (later).
- Game page tabs (2026-12-22): Summary (tiles, key moments, fights; rows jump to Timeline), Timeline (GameStateSection
  map+playback left, `TimelineCharts` compact stack right, aligned via `COMPACT_AXIS_WIDTH`), Builds (`GameBuilds`;
  plan merged into own build by exact start time, `planMerge.ts`). Last tab kept module-level. Open a replay
  file (`GameRef` stored | file) and "Compare with…" (figures from `GameDetail.record`).
- Benchmarks = median + 25–75 % band per matchup, ≥5 games; ⚠ only when worse than the band, else fallback limits.
- Opponent lookup shown, not spoken. All folder settings in Settings; Live keeps cue/align controls.
- Roadmap (user, 2026-12-21, ideas from Replayman): B openings (Benchmarks Openings view: step timings vs pros,
  most typical real pro game, not a composite; pro openings table; Win rates "your opening vs theirs") → A trained
  win-probability line (user can supply more replays) → C approximate minimap. SALT export deferred.
- Win model (A, user): trained in-app (Settings → Win model, Recalibrate on the worker; re-reads replays, no
  stored snapshots), built-in model committed; optional training folders (never imported). Built-in = own +
  ~/Documents/Replays + ~/Documents/Replays-training (SC2ReSet, non-commercial licence: refit without it if the
  app is ever sold); tester replays excluded (a tie on own games). Only 13 own held-out games: own scores are noisy.
- Win model facts: logistic, no intercept, antisymmetric features. `FeatureSpec::CURRENT` (V2) = V1's 11 inputs
  measured against per-matchup, per-minute norms (saved in the model text and `builtin_model.txt`). M1 compare
  (2026-12-21, 18.5k games, `--compare-variants`): norms only best; race-balance inputs hurt own games; time
  effects / late scaling no gain. More data barely moves scores (input-limited). Bump `FEATURE_VERSION` when
  inputs change and regenerate with `--example train_win_model -- --write`. Swings before 3:00 stay dropped:
  early noise in every matchup, not a race artefact.
- Opening builds: `player_build_items` (first 6:00, no workers); a step = nth structure or 1st unit/research,
  kept if ≥ half the pro games made it; ≥5 games per side.
- Minimap (C, 2026-12-21): `Replay.map_record` (cache hashes + sightings: UnitPositions samples, ~11 s, only
  units dealing/taking damage, cell = value/4; deaths). Image = Minimap.tga from Battle.net's cache
  (`map_cache_dirs`: Wine prefix `drive_c/ProgramData/...` or PROGRAMDATA), via s2protocol cache_handles,
  1–30 ms, no app cache. `map_image` returns raw bytes (24-byte header). No map downloads (user).
- Later/deferred: replay viewer (army movement from commands), fights in My stats (not wanted for now).
- Frontend has no formatter dependency: don't run `npx prettier` (it fetched one and reformatted api.ts).

## Overlay (`overlay.rs`)
- Optional, only while a game (not replay) runs, plus 6 s Preview. Linux: `libgtk-layer-shell.so.0` via
  `libloading`, GTK calls on the main thread; missing lib → always-on-top. Without `gtk_layer_set_monitor` KWin uses
  the focused window's screen. First show never drew until `linux.rs` sent a configure after map (found with
  `WAYLAND_DEBUG=client`). Verified on KDE Wayland/gamescope; Windows untested. Closing main window quits.

## Stream card (`stream.rs`, `streamCard.ts`, `streamTrigger.ts`)
- Off by default; while off no server/port. `tiny_http` on 127.0.0.1:`stream.port` (47119), routes `/`,
  `/state`, `/card.png`, Host must be own (DNS rebinding), GET only. Main window draws the PNG; Rust stores it.
- Sent when the recap's game is new (the first recap seen at app start is never sent), ended ≤10 min ago,
  played 1v1, and (Rust) Live isn't loading/playing. Restart on a just-freed port retries 1 s (tiny_http
  closes the listener on its own thread).

## Library, accounts, opponents
- "Me" = toon handle, the profile folder above `Replays/`. Own folders: OS Documents + usual places + Wine/Proton +
  `library.starcraft_folders`; subfolders read too. Per-account exclusion (`library.excluded_accounts`) removes
  games; re-ticking re-imports. Test data: tester account `128936248` (~7k replays) next to the user's `948824`.
- Reference folders: `library.reference_folders`, no overlap with own; removing deletes games, not files.
- `game_key` = end time + duration + sorted toons (revisit for the server). Games < 60 s stored, not listed.
- Opponents = humans on the other team in own played games ≥60 s, by toon; notes/labels by toon. Live matches
  the Client API name case-insensitively, clan prefix stripped (clan tag in the name: unverified).

## Builds and live cues
- Builds: `<data dir>/builds/<matchup>/*.toml`, form editor (TOML comments lost on save), optional `maps`
  (Live has a hand-set map), roulette per game (never twice in a row). Save as build drafts from a replay.
- Client API `:6119/game` works under Proton-GE; no toon/supply, so "me" = known own name, else the only human.
- Cues via `tts` (Linux speech-dispatcher; natural voice = piper, no app code); reminders edited on the Builds tab.
- Voice (`speech.rs`, `cue.voice` = voice id): listed once at poller start, applied by `Announcer::tick`
  each poll. speech-dispatcher's `Tts::voice()` panics (unimplemented): never call it; default = a fresh `Tts`.
  Piper voice names are model paths (UI shows the stem).
- Planned vs actual within 60 s, else "missed"; Chrono rows have no unit and are skipped (user).
- Finished morphs are build steps (user); WarpGate, lift-off, siege stay out. Hallucinations/ForceField skipped.
- Random opponent: Live's matchup is "PvR" (Client API never reveals the race) and loads PvR builds; a
  "PvR" live record matches the replay's PvX, and Planned vs actual lists PvR builds after the matchup's own.
  Own Random: no build loads (own race unknown live), general reminders still run.
- Unsaved build edits: leaving the tab or closing the window asks (Rust holds the close: `close-requested`).

## Replay format facts (s2protocol 6.1.0)
- 22.4 loops/s; `from_seconds` rounds up. `time_utc` = save time (game end), FILETIME.
- Player id = 1-based `player_list` position; `user_id` from that player's `PlayerSetup`. Never match
  `working_set_slot_id` to `slot_id` (wrong when observed). Names are markup (`&lt;Clan&gt;<sp/>Name`).
- Details' race is localized ("Протосс"); unrecognised ones come from the first town hall (v13; fixed 64 stored).
- Stats snapshot every 160 loops from loop 1, duplicates at the end. Unit tag = (index << 18) | recycle.
  `UnitDied` covers morphs (no killer) and cancels (killer = owner); killer unit tag kept as `UnitLife.killer`.
- Structures/warp-ins = `UnitInit`, trained = `UnitBorn`, morphs only `UnitTypeChange` at the finish.
- Chrono Boost ability id 722 (≥87702), 723 (≥93333), 724 (≥97425); older unknown. Research ids only
  verified ≥97563 (older may have shifted too; unchecked).
- Research = (ability id, command index) per building (`abilities.rs`). Rapid-fire casts are
  `CmdUpdateTargetUnit` without ability: use the user's last Cmd. Injects are often commandless (autocast).
- MMR is not in init data; `replay.gamemetadata.json` `Players[].MMR` = rating going in. Customs/vs AI repeat the
  last ladder value (shown anyway: user); team games carry the 1v1 rating, so shown in 1v1s only, never for pros.

## Analysis notes
- Supply block/chrono/inject/larva/probe-gap models are documented in their modules. Inject uptime whole game
  (user), not while ≥198 supply. Spending quotient shown as % of pros, not recalibrated (user).
- Time-based metrics stored per game minute (`player_minutes`); the frontend sums a span (`timeRange.ts`).
  Game time filter (whole/early/mid/late/custom) applies to Games, My stats, game page; recap cards stay whole game.
- Opening tags (`openings.rs`, rules in the module): both players. Lone forward Pylons aren't proxies.
  "Factory expand" covered all untagged Terrans; "Hatch first"/"3 Hatch before pool" all untagged Zergs; ling speed
  and roach rush had no signal. Proxy Hatchery: 7/30 were cancelled; left unmarked (user).
- First fight (stored): first 30 s window with ≥400 army lost by all; pros 5:43, user 6:11. Win-rate grouping only.
- Fights (game page Army section, `fights::fights` + `army.rs`, not stored): runs of ~7 s intervals with ≥150 army
  lost, one quiet interval bridged, ≥400 in all (30 s windows chained pro skirmishes into 8-min fights). Resources
  from snapshots (no cost table across patches); deaths name units with modes folded, free units skipped, killer
  typed at the kill ("killed by" + tooltip). Even = within 20 %. Exploded Banelings aren't in `army_lost`.
- Turning point (`review.rs`/`turn_context.rs`, 1v1, not stored): lead = ∫income − banked − lost; banks at
  the decision; idle ≥50 % of window (lower fired in wins). Card Went well/Cost you: ≥10 % off own usual.
- Army production idle (`production.rs`, not stored): queues per building (Reactor = 2, tracked through
  lift/land), Warp Gates by cooldown; only while ≥150 minerals, not blocked/maxed. Idle share didn't
  separate winner/loser at the user's level, so it only explains the bank fact (≥60 % idle / ≤30 % busy)
  plus a "Production idle" lane (≥half of queues idle): user Protoss 32 % of game vs pros 18 %.
- Game state (game page, `unit_spans.rs` → `game_state.rs`, not stored): unit lives sent whole, the page reads
  any moment (`gameState.ts`); time cursor shared by Svelte context (`timeCursor.ts`; Compare hides it).
  Cocoons = result in production; finish-recorded morphs (Orbital, Lair) back-dated by build time.
- Build supply (`supply_count.rs`, not stored): from units, not snapshots (only every ~7 s). Starts as for
  build steps; Drones leave the replay when their structure finishes (±2 loops), supply freed at placement;
  cancel gives it back; Sentry-made units = hallucinations. A step's count is just before its loop (Zerg
  "13 Pool" keeps the Drone: user). Matched snapshots 94–97 % exactly (98 % within 2 s) on builds ≥97425.
- Build diff (`build_diff.rs`, not stored): nth pairs with nth; fell behind ≥15 s only on milestones (first of
  each structure/research, every town hall) before the first tech split; every nth gave false gaps on real games.
- APM = Cmd + target updates + selection + control groups per real minute; kept out of the review queue.
- Sessions: games ≤1 h apart, ≥2; tilt note after `session.tilt_streak` losses, screen only (user).
- Focus goal `stats.focus_goal` = `metric:since_unix:games`. Worker targets `workers.targets` per matchup.

## Known debt
- Placeholder icon. No navigation history (list scroll is kept: `scrollMemory.ts`; Opponents' inner list isn't).
- Zergling pairs count 2 in drafts. Live build matching on open is unverified.
- Town hall idle = Nexus + CC (`worker_production.rs`), summed per town hall (intended, user); OC/PF morphs
  and flying excluded, CCs that never made an SCV skipped. Internal names `probe*`/`nexusIdle` kept.
- Cleanup pass planned to keep features lean, not bloated (user, 2026-12-20).
