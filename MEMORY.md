# sc2-helper project memory

## Goal
Help a Protoss player (and teammates, Windows + Linux) improve at SC2: build orders with spoken cues by matchup
(auto via Client API); local replay stats benchmarked against pros; much later a self-hosted team server (separate app).

## Architecture and conventions
- Rust workspace `crates/`: `sc2-model`, `sc2-parse` (only `s2protocol` user), `sc2-analysis`, `sc2-store` (SQLite,
  summaries only), `sc2-library` (discovery incl. Wine/Proton, import, watcher), `sc2-live` (Client API, builds).
  Tauri 2 + Svelte 5/TS (pnpm) in `app/`. Pins: Tauri 2.x, TypeScript 6 (svelte-check lacks TS 7).
- Checks: `cargo test -q`, `cargo clippy -q --all-targets`, `cargo fmt --check` (clean), `pnpm check`. serde_json
  in the app crate only for the stream pages' JSON (user, 0.4.0). CI `checks.yml` runs them on Windows (clippy `-D warnings`). Dev profile optimises deps
  (~6x faster parsing); release has no `panic = "abort"` (import catches panics). Frontend has no formatter:
  don't run `npx prettier` (it fetched one and reformatted api.ts).
- `CHANGELOG.md` (Keep a Changelog, user-facing wording): add each change under `[Unreleased]` as made (user).
- App crate helpers: `library.store()?` in commands; `lock_recovering` for UI/status state; `setting_values` for
  on/off and folder-list settings and picked folders.
- Worker thread (own Store) imports + watches, emits `library-changed`; reads on all-but-2 threads. UI reloads lists
  only when `gamesVersion` moves (8k games freeze ~1.7 s: incremental rows if the user notices). DB
  `<app data>/library.sqlite` (Linux ~/.local/share/dev.sc2helper.app/), WAL. A running `pnpm tauri dev` rebuilds on
  every edit and migrates/re-imports the real library mid-change.
- Bump `ANALYSIS_VERSION` when a stored metric changes (→ re-import). The game page re-parses the replay
  (`detail.rs`), so page-only data needs no re-import. Refactor check: dump `analyse_player` before/after on real
  replays in scratch and `cmp`.
- UI: colours/spacing only as `app.css` roles (canvas via `theme.ts`, shared drawing in `canvasText.ts`); errors via
  `describeFailure` + `<ErrorNote>`. Sticky parts offset by `--header-height`; sub-views use `.tab-strip`. Svelte 5
  trims tag-edge whitespace: `{" vs "}`. Window 1440×900, min 1280×720 (user; 1080p at 125 %).
- Layout check: headless Chromium (`~/.cache/ms-playwright/chromium-*`) on a scratch Vite page importing app
  modules (`node_modules` symlinked, `server.fs.allow` the repo). App screenshots: ask the user.

## UI decisions (user)
- Tabs: Live, Recent, Games (list only), My stats (`TrendsPage`), Opponents, Benchmarks (`ProPage`; "Pro" sounded
  paid), Builds, Settings. A game page opens inside its tab; Back returns there.
- Live never shows a game page (must stay ready); its latest-game card (vs own previous 20 in matchup, ≥5, not
  pros) opens games on Recent. Outside a game the guide shows the latest game's matchup (listed even without builds). Overlay is the only second window. Live keeps cue/align/voice controls; all folder
  settings in Settings. Opponent lookup shown, not spoken.
- Recent: session card, last 5, review queue = 5 worst losses of last 30 (`flags.ts`). No "reviewed" mark yet.
- Game page tabs: Summary, Timeline (map+playback left, compact charts right via `COMPACT_AXIS_WIDTH`), Builds
  (plan merged by exact start time, `planMerge.ts`). Open a replay file (`GameRef` stored | file); "Compare with…".
- Benchmarks = median + 25–75 % band per matchup, ≥5 games; ⚠ only when worse than the band, else fallback limits.
- Roadmap B (openings), A (win model), C (minimap) done (2026-12-21). SALT export, replay viewer (army movement),
  fights in My stats: deferred. No map downloads.
- Win model: trained in-app (Settings → Win model, on the worker, re-reads replays), built-in model committed.
  Built-in data includes ~/Documents/Replays-training (SC2ReSet, non-commercial: refit without it if ever sold);
  tester replays excluded. Logistic, no intercept, antisymmetric; inputs vs per-matchup per-minute norms (best of
  the 2026-12-21 compare; more data barely helps). Bump `FEATURE_VERSION` on input changes and regenerate with
  `--example train_win_model -- --write`. Swings before 3:00 dropped (early noise).

## Overlay (`overlay.rs`) and stream pages (`stream.rs`, `stream/`)
- Overlay only while a game (not replay) runs, plus 6 s Preview. Linux: `libgtk-layer-shell.so.0` via
  `libloading`, GTK on the main thread; missing lib → always-on-top. First show needs a configure after map
  (`linux.rs`). Verified on KDE Wayland/gamescope; Windows untested. Closing the main window quits.
- Stream card off by default (no port while off). `tiny_http` on 127.0.0.1:`stream.port` (47119); own Host only,
  GET only. Main window draws the PNG. Sent for a new played 1v1 ended ≤10 min ago (never the first recap at app
  start), not while Live is loading/playing. Restart on a just-freed port retries 1 s.
- Pages `/` card, `/session`, `/opponent`, `/build` (+ `.json`), each its own switch; server runs while any is on,
  off pages 404. Settings live in `Feeds` (read by the server thread). Session summary pushed by App.svelte
  (`streamSessionSummary`); opponent/build from the poller's `observe_live`. Pages render via textContent only.

- OBS scenes (`obs.rs`, crate `sc2-obs`: obs-websocket v5, tungstenite, sync): own thread, off by default, no
  connection while off. Switches only when the wanted scene changes; first state after start/enable never switches;
  hold after a game ends. Password stored plain in settings, redacted from Debug. Recording: starts at loading,
  stops after the hold; never stops a recording OBS already had (declined). `recordings` table matched like
  `live_builds`; game page "Open recording" looks the path up by end time + length (never takes a path from the
  UI), video extensions only, opened via xdg-open/explorer/open. Tests use `sc2-obs` feature `fake` (FakeObs).
  0.4.0 stream features: each optional, default off (user). No chat commands (user).

## Library, accounts, opponents
- "Me" = toon handle (profile folder above `Replays/`). Own folders: Documents + usual places + Wine/Proton +
  `library.starcraft_folders`. Per-account exclusion removes games; re-ticking re-imports. Test data: tester
  account `128936248` (~7k replays) next to the user's `948824`.
- Reference folders: no overlap with own; removing deletes games, not files. `game_key` = end time + duration +
  sorted toons (revisit for the server). Games < 60 s stored, not listed.
- Opponents = humans on the other team in own games ≥60 s, by toon. Live matches the Client API name
  case-insensitively, clan prefix stripped (clan tag in the name: unverified).

## Builds and live cues
- Builds: `<data dir>/builds/<matchup>/*.toml`, form editor (TOML comments lost on save), optional `maps`, roulette
  per game (never twice in a row). Files in `builds.rs`; picked/roulette in `build_choice.rs`; planned vs actual in
  `planned.rs` (within 60 s, else "missed"; Chrono rows skipped: user).
- Client API `:6119/game` works under Proton-GE; no toon/supply, so "me" = known own name, else the only human.
- Cues via `tts`; voice per `cue.voice`, applied by `Announcer::tick` (`speech.rs`). speech-dispatcher's
  `Tts::voice()` panics: never call it; default = a fresh `Tts`. Piper voice names are model paths.
- Finished morphs are build steps (user); WarpGate, lift-off, siege stay out. Hallucinations/ForceField skipped.
- Cues: `speak = false` = shown/checked only; "Key steps only" (`key_steps.rs`, also on drafts); steps ≤4 s after a
  cue join it (mirrored in `cueDensity.ts`); no `say` → short name (`spoken.rs`); per-build `speak_until`.
- Build record: `Store::build_games` filters via `planned_build` (agrees with game page); steps checked in the newest
  20. No "update times from games" (user). Games open inside Builds; App keeps build id + editor tab.
- Random opponent: Live's matchup is "PvR", loads PvR builds; matches the replay's PvX. Own Random: no build loads.

## Replay format facts (s2protocol 6.1.0)
- 22.4 loops/s; `from_seconds` rounds up. `time_utc` = save time (game end). Stats snapshot every 160 loops.
- Player id = 1-based `player_list` position. Never match `working_set_slot_id` to `slot_id`. Names are markup.
- Details' race is localized; unrecognised ones come from the first town hall.
- Unit tag = (index << 18) | recycle. `UnitDied` covers morphs (no killer) and cancels (killer = owner).
  Structures/warp-ins = `UnitInit`, trained = `UnitBorn`, morphs only `UnitTypeChange` at the finish.
- Chrono Boost ability 722 (≥87702), 723 (≥93333), 724 (≥97425). Research ids verified only ≥97563.
  Rapid-fire casts are `CmdUpdateTargetUnit` without ability: use the last Cmd. Injects often commandless.
- MMR from `replay.gamemetadata.json` (rating going in); customs repeat the last ladder value (shown: user);
  shown in 1v1s only, never for pros.

## Analysis decisions
- Inject uptime whole game (user). Spending quotient as % of pros, not recalibrated (user). Time metrics stored
  per game minute; the frontend sums a span. Game time filter applies to lists/stats/game page, not recap cards.
- Opening tags: lone forward Pylons aren't proxies; cancelled Proxy Hatcheries left unmarked (user).
  Structure-based except Worker rush (≥6 workers sighted in an enemy main by 2:00; 1 hit in the library, no
  false positives). Every 1v1 player in the library gets ≥1 tag (2026-12-29). "Unbeatable build" = in-joke
  name (user) for ≥2 proxied Gateways + proxied Forge. FFE kept as a curiosity (0 hits; cannon rushers excluded).
  Home 2-Gate Zealot / late Forge = cannon rush defence, not tagged (user).
- Fights: ~7 s runs ≥150 lost, ≥400 total (30 s windows chained pro skirmishes). Exploded Banelings aren't in
  `army_lost`. Turning point: lead = ∫income − banked − lost; went well/cost you ≥10 % off own usual.
- Production idle only explains the bank fact (≥60 % idle / ≤30 % busy): it didn't separate winners at the
  user's level. User Protoss 32 % of game vs pros 18 %.
- Build supply counted from units (snapshots too sparse); Zerg "13 Pool" keeps the Drone (user); ~95 % exact.
- Build diff: "fell behind" only on milestones before the first tech split (every nth gave false gaps).
- APM kept out of the review queue. Tilt note after `session.tilt_streak` losses, screen only (user).

## Known debt
- Base timings = nth town hall started anywhere (no positions): macro Hatcheries / in-base CCs count, skewing
  Zerg 3rd/4th.
- Placeholder icon. No navigation history (list scroll kept; Opponents' inner list centres the picked player).
- Zergling pairs count 2 in drafts. Live build matching on open is unverified.
- Town hall idle = Nexus + CC summed per town hall (intended); internal names `probe*`/`nexusIdle` kept.
- No frontend unit tests for pure logic.
