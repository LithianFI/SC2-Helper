# Changelog

Notable changes to SC2 Helper. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added
- 4th base timing, compared with pros like the 2nd and 3rd: on the game page, in Benchmarks → Values and
  in My stats. The library is re-read once after updating to fill it in for older games.
- The latest-game card on Live and the post-game stream card show the 3rd base timing.
- New opening tags: "Gate expand" (Protoss: a Gateway, then a Nexus before any tech building) and
  "Worker rush" (most workers taken to fight in the enemy's main in the first two minutes).
- More opening tags: "Unbeatable build" (two Gateways and a Forge, all proxied) and "Forge fast expand"
  (a Forge before the Gateway, then the Nexus within a minute). A proxied Forge now counts as a proxy.

### Changed
- Outside a game, Live shows the builds for the matchup of your latest game instead of the first
  matchup with builds, so a Terran player no longer sees the example PvZ build. With no builds for that
  matchup yet, it says so.
- "One base" is now also given in games that end before 4:00 without an expansion (from 2:00 on), so
  short all-ins are tagged.

## [0.4.0] - 2026-12-29

### Added
- OBS scene switching (Settings → OBS, off by default): OBS changes to your in-game scene when a
  game starts and back to your out-of-game scene after it ends (the game stays on stream for a few
  seconds first, so viewers see the result). A separate loading-screen scene can cover the loading
  screen, keeping your opponent's name off stream. Scenes change only when the game's state does, so a
  scene you pick by hand stays until then. Uses OBS's own WebSocket server (OBS 28 or later); "Test
  connection" lists OBS's scenes to pick from. Replays can switch scenes too, if you choose.
- Record each game with OBS (Settings → OBS, off by default): recording starts at the loading screen and
  stops once the game has ended, and the game's page gets "Open recording" to watch it next to its
  figures. A recording you started yourself in OBS is never stopped. Replays aren't recorded.
- Three more stream pages (Settings → Stream, each off by default), added in OBS as Browser Sources like
  the post-game card: the session score (wins and losses this session, with MMR change and streak if
  you like; back to 0–0 an hour after the last game), an opponent card while a 1v1 loads and for its
  first 20 seconds (their name, race, MMR, your record against them and their usual openings; your notes
  and labels never show), and a build panel while you play with a build (the step you're on and the
  next three). Each page can be restyled with the Browser Source's Custom CSS.

## [0.3.0] - 2026-12-28

### Added
- A Record tab for each build on the Builds tab: your wins and losses with it, how each step usually went
  in your last 20 games with it ("18 s late", "missed 5 of 8", worst first, as on a game page's Builds
  tab), and the games themselves, which open their game page. A game counts when Live had the build
  loaded, or when you picked the build on the game's page. The build list shows each build's wins and
  losses.
- Fewer spoken cues mid-game: each build step can be shown without being spoken (the speaker button on
  the Builds tab, or `speak = false` in the file); it still shows on Live and the overlay and is still
  checked against replays. "Key steps only" keeps tech, expansions, production, upgrades and the first of
  each unit spoken and silences supply, gas, workers, Chrono Boost and repeated units. Builds saved from a
  game page start that way.
- "Until" on the Builds tab (`speak_until` in the file): steps after that time are shown on Live and the
  overlay but not spoken, e.g. once the opening is done. Reminders are still spoken.
- "Shift times…" on the Builds tab moves every step from a time on by some seconds, for when an early
  timing changes.
- "Paste steps…" on the Builds tab reads a build order pasted from a website, one step per line with its
  time (`14  0:18  Pylon`; the supply is optional, notes in brackets are left out). It replaces the steps
  or adds to them; only the key steps of what was pasted are spoken.
- A spoken-cues strip on the Builds tab: one mark per cue across the game's minutes, yellow where cues
  come less than 8 s apart, so a crowded stretch shows before you play it.
- Choose the voice cues are spoken in, on the Live tab next to the map choice, with a Test button
  that says a sample cue (even when muted). Lists the voices installed in Windows, or speech-dispatcher's
  on Linux (piper voices included); your language's voices come first. A voice that's no longer
  installed falls back to the default, with a note.
- A post-game card on stream (Settings → Stream, off by default). After each 1v1, once the replay is
  saved, a card with the result, opponent, MMR, your figures against your average, "Went well" and
  "Cost you" shows for a set time on a page that OBS (or any streaming app) adds as a Browser Source.
  Choose which parts show; "Send test card" shows the latest game's card at once. The page is served
  only on this PC (127.0.0.1), and only while the card is on. No card while the next game is already
  loading or playing, nor for games that ended more than 10 minutes ago.
- A minimap in the game page's game state, following its time: structures where they stood (hollow while
  building), units near where the replay last saw them (where they appeared, in fights and where they died,
  fading over 20 s) and kills marked ×, over the map's own minimap image. The image comes from the map
  files the game keeps once it has downloaded a map, so maps never played or watched on this computer show
  as a plain field. Armies aren't recorded between fights, so the minimap is approximate.
- Chance to win on the game page (1v1s): a chart of your chance over the game, from workers, income, bank,
  army and resources invested, measured against what's usual in that matchup at that minute (a Zerg's early
  drones aren't a lead), with the key moments where it swung most and the fight behind each. Click a moment to
  see it in the game state. Swings in the first three minutes are left out (early on it moves a lot in any game).
- Settings → Win model: recalibrate the model behind the chart to your own games, the reference games and
  optional training folders (replays read only for this, never added to your games or benchmarks). It shows
  how the new model scores on held-out games against the one it replaces and against the lead alone, and
  whether it's right when it's sure; "Use built-in model" goes back. A recalibrated model made for an earlier
  version of the model's inputs is set aside, with a note, until you recalibrate.
- Openings on the Benchmarks tab: pick a matchup, an opening and optionally a map to see when pros start each
  step of it (median and middle half, with supply) next to your own median, marked ⚠ where you're later than
  most pros. It also names the most typical pro game for that opening, the real build closest to all the
  others; open it to save its build. Your library is re-imported once to record the opening builds.
- Which openings pros choose: the Openings view lists each opening of the matchup (or of one map) with how often
  pros opened that way and how it went; click one to time it.
- Filters on the Openings view: the opponent's opening and a minimum game length (both also narrow your own
  games, so like is compared with like), and for pro games only the player, how recent (last 3, 6 or 12 months)
  and wins only.
- My stats → Win rates has "Your opening vs theirs": your record with each of your openings against each of
  your opponents'.
- Game state on the game page, below the timeline: scrub to any moment and see what each player had —
  supply and cap, workers, bank, units, structures and upgrades, with what was being made ("Stalker 6 +2",
  "Gateway 3 +1", research under way). It's read from the replay, so the opponent's army and tech show as
  well as yours. The timeline and charts mark the moment, and a click on them jumps there; ← and →
  step a second (Shift: ten seconds).
- Supply counts in build orders, as pros write them ("14 Pylon", "17 Pool"): on the game page's builds,
  the compare page's build differences, "Planned vs actual" (planned and actual supply) and drafts saved
  from a replay. Counted from the replay's units, it matches the game's own supply count about 95 % of the
  time; a Zerg structure shows the supply you had when you placed it, its Drone still counted. Build
  files take an optional `supply` per step, with a Supply column in the Builds editor; Live and the overlay
  show it ("at 0:18 · 14 supply"), cues don't speak it.
- Build differences on the compare page. The two builds are lined up item by item (your second Gateway
  next to their second Gateway) with how much later or earlier each came; units are hidden until you tick
  "Units too", and "Side by side" still shows both build orders as before. Above the charts: where the
  builds split ("Builds split at 2:50: A made Phoenix, B made Void Ray") and where one side fell behind on
  the bases and tech both took ("A fell 68 s behind between Cybernetics Core and Fleet Beacon"), with each
  side's supply blocks, town hall idle, bank and workers over that stretch. The workers, supply and bank
  charts are now tabs, one at a time, so the page needs less scrolling.
- "Compare with…" also lists pro games of the same matchup, and games that opened like this one come
  first. A pro game or replay file opens from the player of your race.
- Idle army production. When "Decided" says you banked, it now says why: "you had 1,400 unspent to
  their 300, your production idle 79 % of the time" (spend it), or "…, with your production busy: you
  needed more" (build more Gateways or Barracks). The game page timeline has a "Production idle" lane,
  also shaded on the Bank chart: when at least half of your Gateways, Warp Gates, Robotics Facilities,
  Stargates, Barracks, Factories and Starports sat idle while you had 150 minerals or more. A Reactor
  counts as a second queue. Supply blocks and maxed supply don't count. Protoss and Terran.
- Terran worker production gaps: Command Centers not making SCVs, like Nexuses not making Probes. Time
  morphing into an Orbital Command or Planetary Fortress and time flying don't count, and Command Centers
  that never make an SCV (macro Orbitals) are left out. "Nexus idle" is now "Town hall idle" and covers
  both races, on the game page, the lists, My stats, Benchmarks and "Decided" ("your Command Centers idle
  62 % of the time"); the game page's worker chart shows the gaps. Your games are re-analysed once.
- "Decided" on the latest game card and at the top of the game page: when your 1v1 turned for good and
  why, macro first. For example "Fell behind for good at 7:22: you were supply blocked 16 s; your Nexuses
  idle 55 % of the time", or "a fight at 7:32 (26 army supply to their 65) cost 3,800 army and 16 workers
  for 1,800 army and 4 workers". It looks at supply blocks, idle production (Nexuses for Protoss, larvae
  for Zerg), unspent resources, workers, bases and income for both sides, and for fights the army supply
  and upgrades. The game page lists everything found and marks the fight in the Fights list. Team games
  and close games get no line.
- The latest game card's "Best"/"Worst" are now "Went well"/"Cost you", only for figures at least 10 %
  off your usual, and "Cost you" gets ⚠ when it is also worse than three in four pro games.

### Changed
- The app is a smaller download: the program itself is about 40 % smaller.
- Steps a few seconds apart are spoken as one cue ("Gate and Gas") instead of a queue of sentences.
- Steps without their own "say" are spoken in short, as players call them: "Core", "Robo", "Twilight",
  "Gas", "3 Gates", "Ground Weapons 1".
- The Builds tab's editor got a refresh: the build's name as an editable title with its matchup, step
  and spoken counts; steps as a lighter table with a "Spoken as" column showing what each cue says; Unit
  and Count only when "Replay check columns" is on; the build list stays in view, shows step counts and
  the map; files that can't be read are reported above the editor.
- The game page is split into tabs. Summary has the figures, the chance to win's key moments and the fights;
  click a moment or a fight to open it on Timeline. Timeline puts a larger minimap, with play/pause (Space) and
  speed, beside one stack of charts on a shared time axis (lanes, chance to win, army value, workers, supply,
  bank), each reading out its values at the chosen moment; click or drag on any chart to move it. Builds shows
  both builds side by side, the planned build's times and differences in your own build instead of a separate
  table, repeats started together as one row ("Zergling ×4"), a rule at each minute, and where the timeline's
  moment is. Structures and upgrades in the game
  state are folded away until asked for. The page reopens on the tab you used last.

### Fixed
- After picking a voice, the note saying it isn't installed or couldn't be switched to shows right away instead
  of the next time Live opens.
- Back from a game page on Opponents shows the player you were looking at instead of the top of the list.
- Benchmarks listed team and free-for-all games' matchups such as "PPvTZ" in the Values table and the Replays
  matchup filter; both show 1v1s only.
- Chrono Boost is now recognised in replays from before game build 97563 (most pro replay packs), so Chrono
  stats, Benchmarks and the start times of trained units are right for those games too. Your games are
  re-analysed once.

## [0.2.0] - 2026-12-17

### Added
- The status bar shows import progress ("Importing replays… 1,234 / 7,104"), and games appear in the
  lists while a large import runs instead of all at once at the end.
- Zerg openings "Hatch first" and "3 Hatch before pool". Most Zerg players used to have no opening tag;
  your games are re-analysed once to add them.
- The Benchmarks tab shows the benchmark values themselves (median and middle half per matchup, over the
  chosen game time) next to the list of replays they come from.
- The Games list has its own Opponent and Your opening columns.
- Recent tab: your session, your last 5 games side by side (any matchup or one) with figures worse than
  most pro games marked, and "Worth a review": the 5 losses among your last 30 games furthest off the
  benchmarks, worst first.
- Between games, the Live tab shows the latest game card; "Open game" opens it on the Recent tab.
- My stats has Overview, Win rates and Charts views. Win rates break your games down by matchup, map,
  your opening, the opponent's opening, game length, when the first fight happened and how many games
  into a session you were.
- Focus goal: pick one figure to work on; My stats follows your next 10–30 games against the same number
  before, and against pros.
- New figures: APM, army trade (army resources destroyed per army resource lost), and when you started
  your first +1 and +2. They are on My stats, the Benchmarks tab and the Recent tab's review. Your games
  are re-analysed once to add them.
- Terran opening "Factory expand" (Barracks, Factory, then Command Center). Most untagged Terran players
  opened this way; your games are re-analysed once to add it.
- The game page shows the opponent's build order next to yours (pick the opponent in team games); both
  scroll together.
- Open any replay without adding it to your games: "Open replay…" on the Games tab, or drop the file onto
  the window. It opens from your view if you played in it, otherwise the winner's.
- Compare two games: "Compare with…" on a game page picks one of your games (same matchup first) or a
  replay file. Both games' figures, workers, supply and bank charts, and build orders side by side; each
  side can show either player.
- Opponents' MMR: the game page shows both players' MMR in 1v1s, and the Opponents tab, the Live tab's
  opponent lookup and the game page's opponent card show their latest known MMR.
- Your 1v1 MMR, read from each replay: My stats shows the latest one, how much it moved over the games
  shown, and a chart. Games outside the ladder carry your last ladder MMR.
- Army and fights on the game page: both sides' army value over the game with fights shaded, and a table
  of every fight with its time, who traded better, each side's army lost and army before and after, and
  the units, workers and buildings each side lost, and what killed them ("killed by 7 Lurker, 3 Hydralisk";
  hover it to see which unit fell to which).

### Changed
- Closing the window with unsaved build edits asks first, as switching tabs already did.
- Importing is about 10× faster on a multi-core PC: replays are read on several threads (all but two).
- A large import no longer makes the app stutter: progress updates only the status bar, and the game
  lists refresh every 15 seconds while it runs and once at the end.
- The tab bar stays at the top while you scroll.
- The window opens at 1440×900 and can't be made smaller than 1280×720.
- Tabs renamed: Trends is now My stats, and Reference is now Benchmarks.
- The Games tab is just the list; the session and latest game cards moved to the Recent and Live tabs.
- Your own replay folders are now read with their subfolders, so replays sorted into folders inside
  `Replays/Multiplayer` are imported and new ones there are picked up. Replays in them that you did not
  play in (e.g. pro replay packs) are listed as observed games, hidden unless "Show observed games" is on.

### Fixed
- Games from a non-English StarCraft II client showed the players' race as "Unknown", which broke their
  matchup, filters and benchmarks. Races are now read from each player's starting town hall; your games are
  re-analysed once.
- Going back from a game page returns to the same place in the list instead of its top.
- Against a Random opponent, the game page now finds the build you ran live (it was saved as "PvR" while the
  replay says e.g. "PvZ"), and Planned vs actual offers your vs-Random builds too.
- Cancelled buildings no longer count as built. With the extractor trick, a Zerg's first gas read 0:14 and
  the cancelled Extractor showed up in the build order, in planned-vs-actual and in "Save as build".
- A replay saved before the game started (zero length) stopped the whole import, on every start: games
  after it, and any account folders after it, were never imported.
- One replay that cannot be analysed no longer stops the import; it is counted as unreadable and the
  import carries on.

## [0.1.0] - 2026-12-15

First tester builds, for Linux (including SC2 under Wine/Proton) and Windows.

### Replay library
- Finds your StarCraft II replay folders (Windows Documents, OneDrive, Wine/Proton prefixes, or a folder
  added by hand), imports every replay and watches for new games.
- Accounts are listed per Battle.net account, so a shared PC can leave others' games out.
- Games against the AI, games without an opponent and games you only watched are kept apart from your
  played games; games under a minute are left out.

### Games and game page
- Games list with supply blocks, Chrono Boost use, probe gaps, opponent and opening; sortable by date,
  map, opponent or race, and filterable by opening tags.
- A "Latest game" card compares your newest game with your previous 20 in the matchup, and a session
  card sums up the current session, with a break suggestion after a losing streak (adjustable or off).
- Game page: timeline, worker/supply/bank charts, build order with start and finish times (unit starts
  worked back through Chrono Boost and Warp Gate), macro, economy and timing figures, and both
  players' openings with the evidence behind them.
- Planned vs actual: compares the build you used live (or the matchup's build) with what you did.
- Export a game as a PNG summary card or as JSON.

### Analysis and trends
- Economy: unspent resources, income, spending quotient, workers and income at 4/6/8/10 minutes, and
  2nd/3rd base, first gas and Cybernetics Core timings.
- Zerg inject uptime and idle larva; worker targets per matchup ("60 workers by minute 6").
- "Game time" picker on Games, Trends and the game page: whole game, early/mid/late, or chosen minutes.
- Trends tab charts each figure per game with a rolling average, filtered by matchup and range.
- Openings detected for all races: proxies and rushes, expansion order and tech paths.

### Reference (pro) games
- Add folders of pro replay packs (read with their subfolders) and browse them on the Reference tab,
  filtered by matchup, player and opening.
- Pro benchmarks: the pros' median and middle half for each figure on Trends and the game page, and the
  Games list flags only values worse than three in four pro games.

### Opponents
- Opponents tab: everyone you played, with names used, races, record, usual openings and their games;
  add notes and labels per player.
- At the start of a 1v1 the Live tab looks up the opponent and shows your history with them.

### Live mode and builds
- Follows the running game through the game's local Client API: matchup, clock and players.
- Build orders per matchup for all races, with a countdown to the next step and spoken cues a set time
  ahead; reminders per build and for every game.
- Builds tab: create, edit, copy and delete builds; save a build from any game's opening; builds can
  name the maps they are for, with an optional map choice on the Live tab.
- Build order roulette: a random build for the matchup and map each game.
- Optional in-game overlay with the build order, in a chosen corner and screen (Linux: on top of the game
  via gtk-layer-shell; Windows: always-on-top, needs Windowed (Fullscreen) mode).
- The build guide can sit on the left or right, for a second monitor.

### Settings
- Choose which game modes, 1v1 matchups and time range the lists include, game phases, worker targets and
  replay folders.
