# sc2-helper project memory

## Goal
Help a Protoss player (and later teammates, on Windows and Linux) improve at SC2: build orders with spoken
cues by matchup (auto via Client API); local replay stats benchmarked against pros; much later, a
self-hosted server to compare stats across the team (separate app).

## Architecture (agreed)
- Rust workspace, crates under `crates/`; Tauri 2 + Svelte 5/TS (pnpm) in `app/`, crate `sc2-helper-app`.
- `sc2-model` types; `sc2-parse` (only user of `s2protocol`); `sc2-analysis`; `sc2-store` SQLite (summaries
  only); `sc2-library` discovery (Wine/Proton too), import, watcher (stable 1 s); `sc2-live` Client API + builds.
- `CHANGELOG.md` (Keep a Changelog, user-facing wording): add each change under `[Unreleased]` as it is made (user).
- Run `cd app && pnpm tauri dev`. Checks: `cargo test -q`, `cargo clippy -q --all-targets`, `cargo fmt`, `pnpm check`.
- App worker thread (own Store) imports + watches via `WorkerEvent`s, emits `library-changed`. Import reads on
  all-but-2 threads (`import_files`, scoped threads + bounded channel), saves on the worker. UI reloads lists only
  when `LibraryStatus.gamesVersion` moves (≤ every 15 s during imports); a reload of 8k games freezes ~1.7 s.
  DB `<app data dir>/library.sqlite` (Linux: ~/.local/share/dev.sc2helper.app/), WAL mode.
- Pins: Tauri 2.x, TypeScript 6 (svelte-check lacks TS 7). Svelte 5 trims tag-edge whitespace: `{" vs "}`.
- UI: colours and layout spacing (`--space-1..6`) only as `app.css` roles (charts via `theme.ts` getters);
  shared classes there (`.chip`, `.data-table`, `button.primary/.danger/.icon/.list-item/.link`, popovers);
  `app.css` imported first. Errors: `describeFailure` + `<ErrorNote>`, never raw `String(error)`.
  A game page opens inside the tab that opened it; Back returns there. Live first; Settings at the bar's end.
- "Latest game" card (`recap.ts`, Live tab between games): vs own average of previous 20 in matchup, ≥5 (user: not pros).
  Live never shows a game page (must stay ready): its "Open game" opens on the Recent tab.
- Recent tab (`RecentPage`): session card, last 5 played side by side (`RecentGames`, games as columns),
  review queue (`ReviewQueue`: 5 worst losses of last 30 (user), score = Σ `flagOf` severity = distance past
  the pros' band / band width, or past the fallback limit / limit; no "reviewed" mark yet (user: later)). Whole games, pros too (`proWholeRows`).
  ⚠ flag logic shared in `flags.ts` (benchmark band, else fallback limits). Games tab = list only.
  Game page tiles: Macro/Economy/Timings columns; builds of shown player + opponent side by side (user). Window 1440×900, min 1280×720 (user, 2026-12-17; 1080p at 125 %);
  Games list at 1280 needs 1229 of 1246 px. Tabs never shrink, status ellipsizes.
- Header is sticky; it sets `--header-height`, and every sticky part of a page offsets `top` by it.
  Sub-views within a page use the shared `.tab-strip` (Builds editor, Benchmarks Values | Replays).
- Overflow check: headless Chromium + scratch Vite config mocking Tauri, `node_modules` symlinked in.
- Live itself stays in the main window (user); the optional overlay is the only second window. Windows CI: `v*` tag → draft release.
- UI rework (user, 2026-12-17): tab "My stats" = code `TrendsPage`/`trends`. Phases 1–3 done (Live's opponent
  lookup already had record + usual openings; MMR added, see My stats data). Phase 4a done: open a
  replay file (`GameRef` = `{stored: id}` | `{file: path}` for game page, drafts, plan check; owner = an
  included account in it, else winner's view; plan check picks aren't kept for files). 4b done: "Compare with…"
  (`ComparePicker`, `ComparePage` inside GamePage; figures from `GameDetail.record` = the shown player's
  GameRow worked out from the replay, so files/opponents compare too; second game colour `--compare-second`).
  UI rework phases done. Viewer later (user OK to
  defer): parse UnitPositions into the model then (not stored; game page re-parses).

## In-game overlay (`overlay.rs`, Live tab controls)
- Optional (off by default), shown only while a game (not replay) loads/plays, plus a 6 s Preview; corner setting.
  Same page bundle (`main.ts` mounts `OverlayView` for window label `overlay`); step logic in `buildProgress.ts`.
- Linux: `libgtk-layer-shell.so.0` loaded at run time (`libloading`; the crate needs older gtk-rs), overlay
  layer, before first show, all GTK calls via `run_on_main_thread`. Missing lib → always-on-top + note.
  Verified on KDE Wayland over SC2 in gamescope (user). Windows: always-on-top, Windowed (Fullscreen) only, untested.
- Screen setting (`overlay.screen`, key `name@x,y`, empty = largest screen): without `gtk_layer_set_monitor`
  KWin puts the surface on the focused window's screen, i.e. the main window's when it's clicked.
- First show of the layer window never drew: GtkWindow requests its size and freezes until a configure;
  GDK (already that size) sends none. Sizes look right either way, so `linux.rs` always delivers a
  configure after map (harmless when none is awaited).
  Diagnosed with `WAYLAND_DEBUG=client` (no buffer ever attached) — reuse that for future overlay issues.
- Closing the main window quits the app (overlay window would keep it alive).

## Sessions, export
- Session (`session.ts`): played games ≤1 h apart, ≥2; vs previous 50, all matchups. Break note on screen only
  (user), `session.tilt_streak` (3, 0 = off), only while ongoing. Export: PNG card (canvas) + JSON
  `sc2-helper.game` v1 (`gameExport.ts`); `save_export` writes only .png/.json after a content check.

## Opening tags (`sc2_analysis::opening_tags`, `openings.rs`)
- Both players tagged (user); rules/thresholds documented in the module (from 70 own + 59 pro 1v1s).
  Lone forward Pylons aren't proxies (pro warp-in Pylons). `player_tags` (v6), rewritten on re-import.
- List has Your opening + Opponent opening columns (since the 1280 minimum).
- Terran (2026-12-17): all 146 untagged 1v1 Terrans (own + pro) went Rax → Factory → CC → "Factory expand" (Starport
  before the CC stays 1-1-1). Analysis v12.
- Proxy Hatchery (checked 2026-12-17, 30 tagged): 7 cancelled, 23 finished; real Hatcheries at the enemy's natural
  (25–38 cells from their main, ~0:50–1:20). Tag kept as is, cancelled ones not marked (user).
- Zerg (2026-12-17, 3,093 Zerg 1v1 players: own, pro, tester): untagged were all hatch-first → "Hatch first"
  (2nd Hatchery before the Pool), "3 Hatch before pool" replaces it (24 players). Not tagged, no signal:
  ling speed (finishes 3:27–3:40 for most) and roach rush (drones at warren/4:00 show no gap).
  Extractor trick (cancelled Extractor ~0:14) was the Zerg "first gas" until cancels left build steps (v9).

## Opponent database (`sc2-store/src/opponents.rs`, Opponents tab)
- Opponent = human on the other team in own `played` games ≥60 s, by toon; team games per setting (`GameModes`).
  Notes/labels by toon (v7). Lookup shown, not spoken (user). Left 4v4s "Undecided": in games, not W–L.
- Live: `LiveGame::opponent()` (1v1) name → `opponents_named` (any name, case-insensitive, `<X>`/`[X]`
  clan prefix stripped, owners' regions) → `knownOpponents`. Client API clan tag in name: unverified.

## Own replay folders (`accounts.rs`, Settings "Your accounts")
- Found: OS Documents (`app.path().document_dir()`, Windows known folder) + usual places + Wine/Proton,
  plus `library.starcraft_folders` added by hand (StarCraft II dir or Documents holding it).
- Per Battle.net account (shared PCs): `library.excluded_accounts`; unticking removes its games
  (`remove_own_folder`), re-ticking re-imports (user OK). New accounts default to included.
- `Library.folders` (included, shared with Live owners) / `found` (all, for reference overlap) change at runtime.
- All folder settings live in Settings (user); Live tab keeps cues/align controls (user).
- Own folders are read + watched with subfolders too (players sort replays into folders; pro packs in them
  become "observed"). Test data: tester's account `128936248` (5 profiles, ~7k replays, zero-length ones)
  in the Faugus prefix next to the user's `948824`.

## Reference (pro) replay library
- Tab "Benchmarks" (was "Reference"; "Pro" sounded paid: user); code keeps `ProPage`. Values view (default)
  = `BenchmarkValues` table, metric × matchup; Replays view = the list. Matchup + Opening filters: same player.
- Setting `library.reference_folders` (newline-separated), recursive scan + watch, no overlap with own; removing
  deletes games, not files. `games.source` (v5); empty `owner_toon`, `reference:` game_key prefix.
- Benchmarks: `list_reference_rows` (one GameRow per pro player); `trends.ts` `benchmark()` = median +
  25–75 % band per matchup, ≥5 games (user chose a band); My stats, game page tiles. Games list flags a value
  (⚠) only when worse than the band (user choice), else fixed fallback limits.
- Build lists skip hallucinations (creator ability `Hallucination*`) and ForceField. Chrono casts
  (`chrono_casts`, target type at cast) are muted rows on the game page and draft steps behind
  "Include Chrono Boosts" (on); they have no `unit`, so planned-vs-actual skips them (user).
- Save as build: `draft_build` (estimated starts, ×N within 5 s, 6:00) → new `builds/<matchup>/<slug>.toml`; any race.
- Builds tab: form editor (user choice; TOML comments lost on save); ids confined to `<matchup>/<file>.toml`.
- Build `maps = [...]` (optional, empty = any map). The game can't tell the map, so the Live tab has an optional
  hand-set map (`live.map`): choices = builds for it, then any-map ones (`build_choices` ≡ `buildChoices`).
  Map list = own games' maps (newest first) + maps builds name. Builds tab map filter is not saved.
- Build order roulette (`live.build_roulette`): drawn per game in `Announcer::load_build`, for that game only (user),
  never twice in a row, not for replays. New game = Client API showed no game, or the clock went back (a failed
  poll isn't one). `LiveView` carries `buildId`/`isDrawnBuild` so guide + overlay show what the cues follow.
- List sorts saved as `list.games_sort` / `list.opponents_sort` ("key:desc"), default newest first. Games list
  shows opponent names under the matchup (no room for a column at 1024). Settings lists all 9 replay matchups.
  Empty unit/count = from the text (`buildEdit.ts`). Leaving the tab or closing the window asks (close: `UnsavedEdits` flag, Rust holds the close, emits `close-requested`).

## Replay format facts (verified on 113 real replays, builds 97563/98310/98745)
- `s2protocol` 6.1.0 parses all of them (~10 ms each); unknown builds fall back to the 87702 decoder.
- 22.4 game loops per second. `GameLoop::from_seconds` rounds up (first loop where the clock shows it).
- `details.time_utc` is a Windows FILETIME of the replay *save* time (game end). `ext_datetime` is unset.
- Player id = 1-based position in details `player_list`; game-event `user_id` comes from the `PlayerSetup`
  event with that player id. Do NOT match `working_set_slot_id` to `PlayerSetup.slot_id` (wrong when observed).
- Names are SC2 markup: `&lt;Clan&gt;<sp/>Name`. Commands carry only a numeric ability id (Chrono = 724).
- Tracker stats every 160 loops from loop 1; supply already /4096; cap can exceed 200. Unit tag =
  (index << 18) | recycle. `UnitBorn.creator` = producer. `UnitDied` includes morphs (no killer) and cancels
  (killer = the owner; `build.rs` drops cancelled Started steps: unfinished + killer none/owner).
- Warp-ins, structures, add-ons appear as `UnitInit` (Started); trained units as `UnitBorn` (Produced).
  Morphs are only `UnitTypeChange`, at the finish (`CommandCenter→OrbitalCommand`, `X→BanelingCocoon→Baneling`).
- Research commands = (ability id, command index) per building, e.g. 239/1 = Blink (`abilities.rs`, verified
  1896/1935 on 179 replays). Start = last such command in [finish − time − 3 s, finish − time/1.5 + 3 s];
  else finish − time (≈). Trained units: worked back from finish through the producer's (`BuildStep.producer`)
  Chrono windows (×1.5) and, for Gateway units, ×2 after own WarpGateResearch; exact (6/2441 overlaps <1 s).
- Rapid-fire casts are `CmdUpdateTargetUnit` events (no ability): parsed as the user's last Cmd ability.
  ~20% of Chrono casts; Nexus energy model still affords 3451/3458.
- Larvae's `creator` is their Hatchery; an inject pops 3 larvae at once 29 s after the cast. Injects often have
  no command (autocast, presumably), so commands undercount (1436 vs 1878 larva-groups on 75 players).
- "Me" = toon handle (`region-S2-realm-id`), the profile folder name above `Replays/`.

## Analysis models (`sc2-analysis`)
- Supply block: first snapshot with used >= cap (< 200) to the next cap raise or unblocked snapshot (~7 s late).
- Chrono: cast charged to the Nexus with most energy (50 start, 0.7875/s, max 200); 0/1375 unexplained.
- Inject uptime (`inject.rs`): larva groups → [pop − 29 s, pop] per Hatchery, from first Queen, whole game
  (user, 2026-12-15; was first 10 min) but not while ≥198 supply. List column "Chrono / inject".
- Idle larva (`larvae.rs`, Zerg tester idea): Hatchery time at ≥3 larvae (larva = creator Hatchery until its
  Egg type change; verified 105 replays), not while ≥198 supply. Median own-library Zergs 31%, pros 25%.
- Probe gaps: training reconstructed backwards from each birth (12 s, ×1.5 under Chrono, 20 s windows),
  per finished Nexus while workers < `worker_target` (70). Gaps < 0.5 s dropped.

## Store
- `game_key` = end time + duration + sorted toons (copies stored once; revisit for the server).
- Time-based metrics live only per game minute (`player_minutes`, schema v10 dropped the whole-game columns;
  `minutes.rs`). Frontend `timeRange.ts` sums a span's minutes, then takes ratios/SQ (formula is TS-only now).
  "Game time" filter (whole default, early/mid/late from `filter.game_phases` 6/12, custom whole minutes;
  `game_time.rs`) on Games/My stats/game page, pros windowed alike; latest-game/session cards stay whole game.
- Worker targets per matchup (`workers.targets` = "PvZ=5:44,7:66", whole minutes, ≤8): game page tiles +
  dashed chart line, My stats "Worker targets hit (%)". No serde_json in the app crate (plain-text settings).
- Bump `ANALYSIS_VERSION` when a metric changes → re-import. Kinds played/observed/no_opponent/vs_ai; only played in My stats.
- Settings `filter.include_team_games`, `filter.hidden_matchups`, `filter.recency` ("all"/"days:N"; My stats'
  Last 20/50 within it). Filtering frontend-only (`filters.ts`). Games < 60 s stored, not listed (user).
- Game page re-parses (`Store::game_file`, `parse_replay`); payload in `detail.rs`. Charts: uPlot.

## Client API / live (`sc2-live`, ureq without TLS)
- `:6119/game` works under Proton-GE; polled. Keeps last game's players in menus; `/ui` `activeScreens`
  empty in game, `ScreenLoading/…` while loading.
- No toon or supply: "me" = name in `Store::player_names(owner)`, else the only human. Step cues 1v1 only.
- Builds: `<data dir>/builds/<matchup, any race, e.g. TvZ>/*.toml` (name, notes, [[steps]] time "m:ss", text, say,
  unit, count), re-read on every `list_builds`; example seeded only when `builds/` is missing. Picked
  build = setting `build.<matchup>`. Setting `live.align` left/right puts the guide nearer the main screen.
- Cues: `CueTracker` over cue times (each once, `lead` s early, default 5, skips >3 s stale); `cues.rs` via `tts`
  (Linux: speech-dispatcher). Settings `cue.muted`, `cue.lead_seconds`. Reminders (`reminders.rs`): build
  `[[reminders]]` + `builds/reminders.toml` for every game, every ≥10 s, at their time, no lead.
  All reminders edited on the Builds tab (tester missed them in Settings / under steps): sidebar "In every game"
  (autosaved) and a build's Steps | Reminders editor tabs. Live shows a hint when there are none.
- Planned vs actual: `check_build`; units/morphs/research start = finish − build time (`build_times.rs`;
  T/Z measured on 175 replays, no Chrono → "≈"). Matches only within 60 s of the plan, else "missed".
  `DISPLAY_NAMES` map odd replay names (`zerglingmovementspeed` = Metabolic Boost); plans may use either.
- Its build (v9): picked for the game (`game_builds`, by game_key) → ran live (`live_builds` via
  `live_record.rs`; matched on open: matchup, length ±5 s, end ±10 min; unverified) → current selection.

## My stats data (schema v12)
- APM = Cmd + CmdUpdateTarget* + SelectionDelta + ControlGroupUpdate per real minute (`Replay.actions`,
  per minute in `player_minutes.actions`); pros median ~330, user ~172. Kept out of the review queue (always
  below pros). Army trade = army killed / army lost (tracker `*_army` only) over the span, per minute.
- First fight (`fights.rs`): first 30 s window where all players together lost ≥400 army resources; median
  pros 5:43, user 6:11 (1,560 pro + 62 own 1v1 players). Only used as a win-rate grouping, no good/bad side.
- Fights (`fights::fights`, game page Army section via `army.rs`, computed on page load, not stored): runs of
  snapshot intervals with ≥150 army lost, one quiet interval bridged, ≥400 in all (30 s windows chained pro
  skirmishes into 8-min fights). Resources from snapshots (no cost table: patches); deaths name units, modes
  folded (`SiegeTankSieged` → Siege Tank), free units (Broodling, Interceptor, Changeling…) skipped. Verdict
  even within 20 %. Exploded Banelings aren't in `army_lost` (game's own figure). My stats use: later (user).
  Killer = `UnitLife.killer` (UnitDied killer tag) typed at the kill; shown as "killed by" + tooltip per unit.
- +1/+2 started (`timings::upgrade_starts`): first level 1/2 Weapons/Armors/Shields, start via `step_start`
  (research command, else finish − time); none when the game ended before one finished (~half of pro PvX).
- MMR: init data's `scaled_rating` is empty (s2protocol 6.1.0), but `replay.gamemetadata.json` in the MPQ
  has `Players[].MMR` = rating going into the game (`sc2-parse/metadata.rs`, `players.mmr`). Ladder (init
  `game_options.amm`) moves it per game; customs/vs AI repeat the last ladder value, team ladder games don't
  follow results, junk like −36400 in some observed ones. Shown: owner's, 1v1s only, customs included
  (user: still valid), never for pros; My stats tile = latest + change, no pro comparison (`isRating`).
  Opponents: `OpponentSummary.mmr` = latest non-null 1v1 value; game page header shows both in 1v1s.
- Focus goal: setting `stats.focus_goal` = `metric:since_unix:games` (1–100), all matchups, compared with
  as many games before. My stats views: Overview (goal + tiles) | Win rates (`winRates.ts`) | Charts.

## Known debt / open items
- Placeholder icon. No navigation history; list scroll (not filters) lost on return from a game page.
- Natural voice (Linux, no app code): `piper-tts-bin` (AUR) + speech-dispatcher `modules/piper-generic.conf`.
- Spending quotient shown as % of pros, not recalibrated (ours runs high; pros ~115–125; user decision).
- Sentry 23, Shadow Stride 100, Tectonic Destabilizers 100 user-confirmed (too rare to measure). Localized
  race names → `Race::Unknown`. Zergling pairs count 2 in drafts. Live Random race never matches a replay.
- Finished morphs (Orbital/PF/Lair/Hive/Greater Spire/Baneling/Ravager/Lurker/Brood Lord/Overseer) are build
  steps (user, 2026-12-14); WarpGate, lift-off, siege stay out.
- A running `pnpm tauri dev` rebuilds on every edit and migrates/re-imports the real library mid-change.
- "Nexus idle" sums per-Nexus gaps (overlapping when several idle at once), as the list's metric does.
