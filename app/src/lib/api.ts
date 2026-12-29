// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";

export type GameKind = "played" | "observed" | "noOpponent" | "versusAi";

/** A game as stored, with its time-based figures by game minute. `timeRange.ts` turns it into a
 * `GameRow` for a chosen part of the game. */
export interface GameRecord {
  id: number;
  owner: string;
  kind: GameKind;
  map: string;
  endedAtUnix: number;
  durationSeconds: number;
  matchup: string | null;
  race: string | null;
  result: "Win" | "Loss" | "Tie" | "Undecided" | null;
  /** Empty when the player has no metrics. */
  minutes: MinuteRow[];
  secondBaseSeconds: number | null;
  thirdBaseSeconds: number | null;
  fourthBaseSeconds: number | null;
  firstGasSeconds: number | null;
  cyberneticsCoreSeconds: number | null;
  /** When the armies first lost a fight's worth between them (400 resources within 30 s). */
  firstFightSeconds: number | null;
  /** Starts of the first level 1 and level 2 weapons, armor or shields upgrade. */
  firstUpgradeSeconds: number | null;
  secondLevelUpgradeSeconds: number | null;
  /** Workers and income at fixed minutes the game lasted to. */
  checkpoints: { minute: number; workers: number; income: number }[];
  /** Opening tags of this row's player and their opponents, by time. */
  tags: OpeningTag[];
  /** Players on other teams; empty for reference rows and watched games. */
  opponentNames: string[];
  /** Matchmaking rating going into the game; 1v1s only, never for reference rows. Outside ladder
   * games it repeats the last ladder rating. */
  mmr: number | null;
}

/** A game with its figures over one part of the game (see `timeRange.ts`); null where the game
 * has no such figure or none in that part. */
export interface GameRow extends GameRecord {
  supplyBlockedSeconds: number | null;
  chronoUsedPercent: number | null;
  /** Zerg: share of Hatchery time under inject. */
  injectUptimePercent: number | null;
  /** Town hall idle: Nexus or Command Center; named for Probes, as stored before Terran had it. */
  probeIdlePercent: number | null;
  /** Zerg: share of Hatchery time sitting at three or more larvae. */
  larvaIdlePercent: number | null;
  spendingQuotient: number | null;
  averageUnspent: number | null;
  /** Minerals + gas per minute, averaged. */
  averageIncome: number | null;
  /** Share of the matchup's worker targets reached, of those the game lasted to. */
  workerTargetsHitPercent: number | null;
  /** Orders, selections and control group changes per minute. */
  apm: number | null;
  /** Army resources destroyed per army resource lost; null if no army was lost. */
  armyTrade: number | null;
}

/** One game minute `[m:00, m+1:00)`; the last may be partial. Race figures are null for other races. */
export interface MinuteRow {
  supplyBlockedSeconds: number;
  /** Supply blocks that started in this minute. */
  supplyBlocks: number;
  /** At the minute's end, or the game's end in its last minute. */
  workers: number;
  /** Stats snapshots in the minute, and their banked and income totals, for averages. */
  snapshots: number;
  unspentTotal: number;
  incomeTotal: number;
  /** In casts: used, energy that came in, energy lost at full. */
  chrono: { casts: number; available: number; wasted: number } | null;
  /** Nexus or Command Center time not making workers, out of the time it could (below the worker
   * target). Named for Probes, as stored before Terran had it. */
  probes: IdleMinute | null;
  /** Hatchery time under inject, out of the time it could be. */
  inject: { injects: number; injectedSeconds: number; possibleSeconds: number } | null;
  /** Hatchery time at three or more larvae, out of its time. */
  larvae: IdleMinute | null;
  /** Orders, selections and control group changes. */
  actions: number;
  /** Army resources lost and destroyed of the opponent's. */
  armyLost: number;
  armyKilled: number;
}

export interface IdleMinute {
  idleSeconds: number;
  possibleSeconds: number;
}

export interface OpeningTag {
  name: string;
  seconds: number;
  /** Readable evidence, e.g. "Gateway at 0:50, 105 cells from their main…". */
  detail: string;
  /** The shown player's own tag, rather than an opponent's. */
  isOwn: boolean;
}

export interface FolderInfo {
  toon: string;
  path: string;
}

export interface LibraryStatus {
  folders: FolderInfo[];
  /** Folders of reference games, such as pro replay packs. */
  referenceFolders: string[];
  isImporting: boolean;
  isWatching: boolean;
  /** Files the running import has gone through, out of `importTotal`. */
  importDone: number;
  importTotal: number;
  imported: number;
  failed: number;
  lastError: string | null;
  /** Goes up when the game lists should be reloaded; import progress alone doesn't move it. */
  gamesVersion: number;
  /** The win model is being recalibrated: files read of `trainingTotal`. */
  isTraining: boolean;
  trainingDone: number;
  trainingTotal: number;
  /** Why the last recalibration kept the model it had. */
  trainingError: string | null;
}

export const listGames = () => invoke<GameRecord[]>("list_games");
export const libraryStatus = () => invoke<LibraryStatus>("library_status");

export interface ReferencePlayer {
  /** The replay's player id, for opening the game from this player's view. */
  playerId: number;
  name: string;
  clanTag: string | null;
  race: string;
  result: "Win" | "Loss" | "Tie" | "Undecided";
  team: number;
  /** From this player's point of view, e.g. PvZ. */
  matchup: string;
  /** Their opening tags, by time. */
  tags: OpeningTag[];
}

export interface ReferenceGame {
  id: number;
  map: string;
  endedAtUnix: number;
  durationSeconds: number;
  players: ReferencePlayer[];
}

/** Every player of every pro game as a row from that player's view, for benchmarks. */
export const listReferenceRows = () => invoke<GameRecord[]>("list_reference_rows");
export const listReferenceGames = () => invoke<ReferenceGame[]>("list_reference_games");
/** One opening's start times, median and middle half, over the games that made the step. */
export interface StepSpread {
  medianSeconds: number;
  lowSeconds: number;
  highSeconds: number;
  medianSupply: number;
  games: number;
}

export interface OpeningStep {
  name: string;
  /** 1 for the first of the name; only structures go past 1. */
  nth: number;
  kind: "structure" | "research" | "unit";
  reference: StepSpread;
  /** Null when too few of your games made the step. */
  own: StepSpread | null;
  /** Your median start is past the pros' middle half. */
  isLate: boolean;
}

/** The pro game whose opening is closest to the others. */
export interface TypicalGame {
  gameId: number;
  playerId: number;
  name: string;
  opponent: string | null;
  map: string;
  endedAtUnix: number;
  result: string;
}

export interface OpeningTimings {
  referenceGames: number;
  ownGames: number;
  /** Below this many games a side has no timings. */
  minGames: number;
  steps: OpeningStep[];
  typical: TypicalGame | null;
}

/** `map` null for every map. */
/** Which games to time. The opponent's opening and the game length hold for your games too; the rest
 * are about the pros only. */
export interface OpeningFilters {
  map: string | null;
  opponentOpening: string | null;
  minDurationSeconds: number | null;
  proPlayer: string | null;
  sinceUnix: number | null;
  isWinsOnly: boolean;
}

export const openingTimings = (matchup: string, opening: string, filters: OpeningFilters) =>
  invoke<OpeningTimings>("opening_timings_view", { matchup, opening, filters });
export const addReferenceFolder = (path: string) => invoke<void>("add_reference_folder", { path });
/** Also removes the folder's games from the library; the files stay. */
export const removeReferenceFolder = (path: string) => invoke<void>("remove_reference_folder", { path });

export interface ProfileRow {
  toon: string;
  /** 1 Americas, 2 Europe, 3 Korea, 5 China. */
  region: number;
  /** From the profile's newest replay; null when it has none readable. */
  name: string | null;
  path: string;
}

/** A Battle.net account: one person, with a profile per region. */
export interface AccountRow {
  id: string;
  isIncluded: boolean;
  profiles: ProfileRow[];
}

export interface StarcraftFolderRow {
  path: string;
  /** Added by hand, so it can be removed; found ones cannot. */
  isAdded: boolean;
}

export interface AccountsView {
  starcraftFolders: StarcraftFolderRow[];
  accounts: AccountRow[];
}

export const listAccounts = () => invoke<AccountsView>("list_accounts");
/** Leaving an account out removes its games from the library (the files stay); including it re-imports them. */
export const setAccountIncluded = (account: string, isIncluded: boolean) =>
  invoke<void>("set_account_included", { account, isIncluded });
/** The StarCraft II folder, or the Documents folder holding it. */
export const addStarcraftFolder = (path: string) => invoke<void>("add_starcraft_folder", { path });
export const removeStarcraftFolder = (path: string) => invoke<void>("remove_starcraft_folder", { path });

/** Tells the app whether the Builds tab holds unsaved edits, so closing the window asks first. */
export const setUnsavedEdits = (hasUnsaved: boolean) => invoke<void>("set_unsaved_edits", { hasUnsaved });
/** Closes the main window (and the app) without asking about unsaved edits again. */
export const closeMainWindow = () => invoke<void>("close_main_window");
/** The window was asked to close while edits were unsaved; it stays open until `closeMainWindow`. */
export const onCloseRequested = (handler: () => void): Promise<UnlistenFn> => listen("close-requested", handler);

export const onLibraryChanged = (handler: (status: LibraryStatus) => void): Promise<UnlistenFn> =>
  listen<LibraryStatus>("library-changed", (event) => handler(event.payload));

export interface BuildStepRow {
  /** When it started (or the Chrono Boost was cast). */
  seconds: number;
  /** Worked out from the finish time rather than seen in the replay. */
  isEstimated: boolean;
  /** When trained units, morphs and research finished; null for the rest. */
  finishedSeconds: number | null;
  /** "chrono" is a Chrono Boost cast; its name says on what. */
  kind: "started" | "produced" | "researched" | "chrono";
  name: string;
  /** Supply used when it started ("14 Pylon"); null for Chrono Boosts. */
  supply: number | null;
}

/** Equal-length columns, one entry per stats snapshot (~7 s apart). */
export interface StatsSeries {
  seconds: number[];
  workers: number[];
  supplyUsed: number[];
  supplyCap: number[];
  minerals: number[];
  vespene: number[];
}

export interface TimeRange {
  startSeconds: number;
  endSeconds: number;
}

export interface UnitsLost {
  name: string;
  count: number;
}

/** One side of a fight: the shown player's team, or the other. Resources come from the game's
 * stats snapshots, so they cover up to ~7 s around the fight. */
export interface FightSide {
  armyBefore: number;
  armyAfter: number;
  armyLost: number;
  /** Army units, most first. */
  unitsLost: UnitsLost[];
  workersLost: number;
  structuresLost: number;
  /** What killed this side's losses, by killer type, most first; unattributed kills left out. */
  killedBy: UnitsLost[];
  /** Each lost type by its killer (null: the replay doesn't say), most first. */
  lossesTo: { name: string; killer: string | null; count: number }[];
}

export interface WinChance {
  seconds: number[];
  /** 0–1, the shown player's. */
  chance: number[];
  /** Where the chance moved most, in time order. */
  swings: Swing[];
  /** Recalibrated to the library rather than the built-in model. */
  isCustomModel: boolean;
}

export interface Swing {
  fromSeconds: number;
  toSeconds: number;
  /** Change in the shown player's chance, e.g. −0.3. */
  change: number;
  /** Into the army view's fights, when one overlaps the swing. */
  fightIndex: number | null;
}

export interface Fight {
  startSeconds: number;
  endSeconds: number;
  /** By army resources lost; even within a fifth. */
  verdict: "won" | "lost" | "even";
  own: FightSide;
  enemy: FightSide;
}

/** From the shown player's side; values per stats snapshot. */
export interface ArmyView {
  seconds: number[];
  ownValue: number[];
  enemyValue: number[];
  fights: Fight[];
}

/** When the game turned for good, from the shown player's side. */
export interface TurningPoint {
  /** The last moment the lead was on the losing side. */
  atSeconds: number;
  /** Before the opening was over: the winner led from early on. */
  isEarly: boolean;
  decidedSeconds: number;
  /** The shown player's lead in resources invested when it was decided; negative behind. */
  lead: number;
  /** Into `army.fights`, when a fight decided it. */
  fightIndex: number | null;
  /** The armies that met in that fight. */
  fight: { own: TurnArmy; enemy: TurnArmy; ownTopKiller: string | null } | null;
  /** When no fight did: income per minute over the turn, banked when decided. */
  economy: { ownIncome: number; enemyIncome: number; ownBanked: number; enemyBanked: number } | null;
  /** Each side's macro from a minute before the turn until it was decided. */
  own: TurnMacro;
  enemy: TurnMacro;
}

export interface TurnArmy {
  armySupply: number;
  /** Highest finished combat upgrade levels of any kind. */
  weapons: number;
  armor: number;
}

export interface TurnMacro {
  race: string;
  supplyBlockedSeconds: number;
  /** Share (0–1) of town hall time: Nexus or Command Center time not making workers; Zerg Hatchery time
   * at three or more larvae. */
  productionIdleShare: number | null;
  /** Share (0–1) of army production time (Gateways to Starports) idle while the side could spend; null for
   * Zerg. */
  armyProductionIdleShare: number | null;
  /** At the turn. */
  workers: number;
  bases: number;
  /** When it was decided. */
  isMaxed: boolean;
}

export interface GameDetail {
  map: string;
  endedAtUnix: number;
  durationSeconds: number;
  /** Whose view is shown: the requested player, else the owner, else the replay's first. */
  playerId: number;
  playerName: string;
  /** Everyone in the game, for switching the view where the owner did not play. */
  players: { playerId: number; name: string; race: string; mmr: number | null }[];
  isOwner: boolean;
  race: string;
  result: "Win" | "Loss" | "Tie" | "Undecided";
  matchup: string;
  opponents: string[];
  /** Accounts of the human opponents, matching `OpponentRow.toon`. */
  opponentToons: string[];
  build: BuildStepRow[];
  workersBuilt: number;
  /** Builds of the players on other teams, in player id order. */
  opponentBuilds: { playerId: number; name: string; race: string; build: BuildStepRow[] }[];
  series: StatsSeries;
  army: ArmyView;
  /** 1v1s only; null when the lead never got decisive. */
  turningPoint: TurningPoint | null;
  /** The shown player's chance to win over the game; 1v1s only. */
  winChance: WinChance | null;
  supplyBlocks: TimeRange[];
  /** When Nexuses or Command Centers weren't making workers. */
  probeGaps: TimeRange[];
  /** When at least half of the army production that could work didn't, with money to spend; empty for Zerg. */
  productionIdle: TimeRange[];
  /** As in the games list. */
  minutes: MinuteRow[];
  secondBaseSeconds: number | null;
  thirdBaseSeconds: number | null;
  fourthBaseSeconds: number | null;
  tags: OpeningTag[];
  /** What each player had at any moment, the shown player's team first. */
  gameState: PlayerState[];
  /** Where things stood and moved, for the game state's minimap. */
  minimap: MapView;
  /** The shown player's figures as the lists have them, worked out from the replay; `id` is 0. */
  record: GameRecord;
}

/** One player's units, structures and upgrades over the game, to read any moment off. */
export interface PlayerState {
  playerId: number;
  name: string;
  race: string;
  /** On the shown player's team (the shown player included). */
  isShownTeam: boolean;
  entries: StateEntry[];
  /** Supply used from each time on, as `[seconds, supply]` steps in time order. */
  supply: [number, number][];
  /** The supply cap from each time on, as `[seconds, cap]` steps in time order. */
  cap: [number, number][];
  /** Unspent resources at each stats snapshot (~7 s apart). */
  bank: { seconds: number; minerals: number; vespene: number }[];
}

export interface StateEntry {
  name: string;
  kind: "worker" | "unit" | "structure" | "upgrade";
  startedSeconds: number;
  /** Null if it never finished. */
  finishedSeconds: number | null;
  /** Null if it lasted to the end. */
  endedSeconds: number | null;
}

/** From `playerId`'s view if given; see `GameDetail.playerId`. */
/** A game the pages can show: one in the library, or a replay file opened without importing it. */
export type GameRef = { stored: number } | { file: string };

/** The stored game's id; null for an opened file. */
export const storedId = (game: GameRef): number | null => ("stored" in game ? game.stored : null);

/** Tells games apart, e.g. to redraw a page for another game. */
export const gameKey = (game: GameRef): string => ("stored" in game ? `stored:${game.stored}` : `file:${game.file}`);

const REPLAY_EXTENSION = ".sc2replay";

/** Calls `onDrop` with the first replay among files dropped onto the window. */
export const onReplayDropped = (onDrop: (path: string) => void): Promise<UnlistenFn> =>
  getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== "drop") return;
    const replay = event.payload.paths.find((path) => path.toLowerCase().endsWith(REPLAY_EXTENSION));
    if (replay !== undefined) onDrop(replay);
  });

/** Map cells: x from `left` to `right`, y from `bottom` to `top`. */
export interface MapArea {
  left: number;
  bottom: number;
  right: number;
  top: number;
}

export interface MapView {
  /** For `mapImage`; empty when the replay names none. */
  cacheHandles: string[];
  /** Everything seen, with a margin: the area drawn when there is no map image. */
  bounds: MapArea;
  structures: MapStructure[];
  units: MapUnit[];
  resources: MapResource[];
}

export interface MapStructure {
  playerId: number;
  x: number;
  y: number;
  /** Cells per side. */
  size: number;
  startedSeconds: number;
  finishedSeconds: number | null;
  endedSeconds: number | null;
}

export interface MapUnit {
  playerId: number;
  isWorker: boolean;
  /** `[seconds, x, y]` in time order, from where it appeared; a death is the last. */
  sightings: [number, number, number][];
  endedSeconds: number | null;
  wasKilled: boolean;
}

export interface MapResource {
  x: number;
  y: number;
  isGas: boolean;
  endedSeconds: number | null;
}

/** The map's own minimap, cropped to `playable`; RGBA rows from the top. */
export interface MapImage {
  width: number;
  height: number;
  pixels: Uint8ClampedArray;
  playable: MapArea;
}

/** Six little-endian u32s (width, height, playable left, bottom, right, top), then the pixels. */
const MAP_IMAGE_HEADER_BYTES = 24;

/** `null` when no Battle.net cache on this computer has the map. */
export async function mapImage(cacheHandles: string[]): Promise<MapImage | null> {
  const buffer = await invoke<ArrayBuffer>("map_image", { cacheHandles });
  if (buffer.byteLength <= MAP_IMAGE_HEADER_BYTES) return null;
  const header = new DataView(buffer, 0, MAP_IMAGE_HEADER_BYTES);
  const word = (index: number) => header.getUint32(index * 4, true);
  const [width, height] = [word(0), word(1)];
  const pixels = new Uint8ClampedArray(buffer, MAP_IMAGE_HEADER_BYTES);
  if (pixels.length !== width * height * 4) return null;
  return { width, height, pixels, playable: { left: word(2), bottom: word(3), right: word(4), top: word(5) } };
}

export const gameDetail = (game: GameRef, playerId: number | null = null) =>
  invoke<GameDetail>("game_detail", { game, playerId });

export type ExportKind = "png" | "json";
/** Writes an export to a path from a save dialog; returns where it went (an extension may be added). */
export const saveExport = (path: string, kind: ExportKind, contents: Uint8Array) =>
  // As a plain array: invoke sends arguments as JSON, which has no byte arrays.
  invoke<string>("save_export", { path, kind, contents: Array.from(contents) });

export interface LivePlayer {
  name: string;
  race: string;
  isHuman: boolean;
}

export type LiveView =
  | { state: "offline" }
  | { state: "menus" }
  | {
      state: "game";
      phase: "loading" | "playing" | "ended";
      isReplay: boolean;
      displayTime: number;
      players: LivePlayer[];
      /** Index into `players` of the user, when recognised. */
      me: number | null;
      matchup: string | null;
      /** The 1v1 opponent's matches in the opponent database; several players can share a name. */
      knownOpponents: OpponentRow[];
      /** The build the cues follow. */
      buildId: string | null;
      /** Drawn by build order roulette for this game. */
      isDrawnBuild: boolean;
    }
  | { state: "error"; message: string };

export const liveState = () => invoke<LiveView>("live_state");

export const onLiveChanged = (handler: (view: LiveView) => void): Promise<UnlistenFn> =>
  listen<LiveView>("live-changed", (event) => handler(event.payload));

export interface BuildStep {
  atSeconds: number;
  text: string;
  say: string | null;
  /** What the step is checked against: the file's unit, else taken from the text. */
  unit: string;
  count: number;
  /** Supply to start it at, if the build says. */
  supply: number | null;
  /** Spoken as a cue; silent steps are still shown and checked. */
  speak: boolean;
}

export interface Build {
  /** Path under the builds folder, e.g. `PvZ/blink.toml`. */
  id: string;
  matchup: string;
  name: string;
  notes: string | null;
  /** Maps it is for, as replays name them; empty means any map. */
  maps: string[];
  /** Steps after this are shown, not spoken; null means all game. */
  speakUntilSeconds: number | null;
  steps: BuildStep[];
  reminders: Reminder[];
}

/** Spoken at `atSeconds`, then every `everySeconds` until `untilSeconds` (inclusive) if set. */
export interface Reminder {
  atSeconds: number;
  everySeconds: number | null;
  untilSeconds: number | null;
  text: string;
  say: string | null;
}

export interface BuildsView {
  folder: string;
  builds: Build[];
  errors: { path: string; message: string }[];
  /** Matchup → id of the build picked last for it. */
  selected: Record<string, string>;
}

export const listBuilds = () => invoke<BuildsView>("list_builds");
export const selectBuild = (matchup: string, id: string) => invoke<void>("select_build", { matchup, id });

/** A build as the Builds tab edits it; empty strings mean "not set". */
export interface BuildEdit {
  name: string;
  notes: string;
  maps: string[];
  speakUntilSeconds: number | null;
  steps: {
    atSeconds: number;
    text: string;
    say: string;
    unit: string;
    count: number;
    supply: number | null;
    speak: boolean;
  }[];
  reminders: Reminder[];
}

/** The map the user says they are on (the game can't tell), and whether each game draws a build. */
export interface LiveBuildOptions {
  map: string | null;
  isRoulette: boolean;
}
export const liveBuildOptions = () => invoke<LiveBuildOptions>("live_build_options");
export const setLiveBuildOptions = (options: LiveBuildOptions) =>
  invoke<void>("set_live_build_options", { options });

/** Saves over an existing build, keeping its file name. */
export const saveBuild = (id: string, build: BuildEdit) => invoke<void>("save_build", { id, build });
/** Saves as a new file in the matchup's folder; returns its id. */
export const createBuild = (matchup: string, build: BuildEdit) => invoke<string>("create_build", { matchup, build });
export const deleteBuild = (id: string) => invoke<void>("delete_build", { id });
/** Reminders spoken in every game, whatever the build. */
export const generalReminders = () => invoke<Reminder[]>("general_reminders");
export const saveGeneralReminders = (reminders: Reminder[]) => invoke<void>("save_general_reminders", { reminders });
/** Names a step's unit can be checked against. */
export const knownBuildUnits = () => invoke<string[]>("known_build_units");
/** What each step's cue says (its say, else its text in short), as Live speaks it. */
export const spokenStepTexts = (steps: { text: string; say: string }[]) =>
  invoke<string[]>("spoken_step_texts", { steps });
export interface BuildGameRow {
  gameId: number;
  endedAtUnix: number;
  map: string;
  durationSeconds: number;
  matchup: string;
  result: string;
  opponent: string | null;
}

export interface StepRecord {
  plannedSeconds: number;
  text: string;
  /** The replay check knows what the step makes. */
  isChecked: boolean;
  /** Checked games in which it was made. */
  made: number;
  /** Checked games in which none were made. */
  missed: number;
  /** Median of started minus planned where made; positive is late. */
  medianDelaySeconds: number | null;
}

/** The games played with a build (picked on their page, or recorded live), and how its steps went. */
export interface BuildRecord {
  games: BuildGameRow[];
  wins: number;
  losses: number;
  /** Newest games whose replays were read for `steps`. */
  checkedGames: number;
  unreadableGames: number;
  /** In the build's order. */
  steps: StepRecord[];
}
export const buildRecord = (buildId: string) => invoke<BuildRecord>("build_record", { buildId });
/** Wins and losses by build id, for builds with games. */
export const buildResults = () => invoke<Record<string, { wins: number; losses: number }>>("build_results");
/** For each step's unit, whether "Key steps only" keeps it spoken. */
export const keyBuildSteps = (units: string[]) => invoke<boolean[]>("key_build_steps", { units });

export interface CueSettings {
  isMuted: boolean;
  /** How long before a step's time it is spoken. */
  leadSeconds: number;
  speechError: string | null;
  /** The chosen voice's id; null is the system default. */
  voice: string | null;
  /** The installed voices, listed when speech starts. */
  voices: VoiceOption[];
  /** Why the chosen voice isn't speaking, if it isn't. */
  voiceNote: string | null;
}
export interface VoiceOption {
  id: string;
  name: string;
  /** A BCP 47 tag, e.g. "en-US". */
  language: string;
}

export const cueSettings = () => invoke<CueSettings>("cue_settings");
export const setCueSettings = (isMuted: boolean, leadSeconds: number) =>
  invoke<CueSettings>("set_cue_settings", { isMuted, leadSeconds });
/** Takes effect within a poll (about a second). */
export const setCueVoice = (voice: string | null) => invoke<CueSettings>("set_cue_voice", { voice });
/** The cue settings after the live poller changed them: a new voice applied, with its note. */
export const onCueSettingsChanged = (handler: (settings: CueSettings) => void): Promise<UnlistenFn> =>
  listen<CueSettings>("cue-settings-changed", (event) => handler(event.payload));
/** Speaks a sample in the chosen voice, even when muted. */
export const testCueVoice = () => invoke<void>("test_cue_voice");

export interface StepCheck {
  plannedSeconds: number;
  text: string;
  count: number;
  isChecked: boolean;
  /** When the first one started; null if not checked or none were made. */
  actualSeconds: number | null;
  found: number;
  /** The start was worked out from a finish time (trained units, research). */
  isEstimated: boolean;
  /** Supply used when the first one started. */
  actualSupply: number | null;
  /** The build's supply for the step, if it gives one. */
  plannedSupply: number | null;
}

export const compareBuild = (game: GameRef, buildId: string, playerId: number) =>
  invoke<StepCheck[]>("compare_build", { game, buildId, playerId });

/** Two games' builds item by item: the nth of each item paired with the other side's nth. */
export interface BuildDiff {
  /** By the earlier start of the two. */
  rows: BuildDiffRow[];
  /** The first item each side made that the other never did, both games still running. */
  split: { atSeconds: number; aOnly: NamedStart | null; bOnly: NamedStart | null } | null;
  /** Where one side lost the most time against the other on pace-setting structures. */
  fellBehind: FellBehind | null;
}

export interface BuildDiffRow {
  /** As the game shows it. */
  name: string;
  kind: "structure" | "research" | "unit";
  /** Null where that side made fewer. */
  a: DiffStart | null;
  b: DiffStart | null;
}

export interface DiffStart {
  seconds: number;
  isEstimated: boolean;
  /** Supply used when it started. */
  supply: number;
}

export interface NamedStart {
  name: string;
  seconds: number;
}

export interface FellBehind {
  side: "A" | "B";
  lostSeconds: number;
  /** Null for the game's start. */
  from: string | null;
  to: string;
  /** The span on each side's own clock. */
  aWindow: [number, number];
  bWindow: [number, number];
  a: PaceSide;
  b: PaceSide;
}

/** One side's macro within its own window. */
export interface PaceSide {
  supplyBlockedSeconds: number;
  /** Share (0–1) of town hall time not making workers; Zerg: Hatchery time at 3+ larvae. */
  productionIdleShare: number | null;
  averageBank: number | null;
  /** At the window's start. */
  workers: number;
}

export const compareBuilds = (a: GameRef, aPlayerId: number, b: GameRef, bPlayerId: number) =>
  invoke<BuildDiff>("compare_builds", { a, aPlayerId, b, bPlayerId });

export interface PlannedBuild {
  /** Null when neither picked nor recorded live, or when "None" was picked. */
  buildId: string | null;
  /** Picked on the game page, ran in live mode, or unknown. */
  source: "picked" | "live" | "none";
}

/** `matchup`: the game's, from the shown player's side. */
export const plannedBuild = (gameId: number, matchup: string) =>
  invoke<PlannedBuild>("planned_build", { gameId, matchup });
/** `buildId` null: no plan. */
export const pickGameBuild = (gameId: number, buildId: string | null) =>
  invoke<void>("pick_game_build", { gameId, buildId });

export interface GameFilters {
  /** 2v2 and larger. */
  includeTeamGames: boolean;
  /** 1v1 matchups to leave out, e.g. "PvT". */
  hiddenMatchups: string[];
  recency: Recency;
  /** The part of each game the stats cover. */
  gameTime: GameTime;
  gamePhases: GamePhases;
}

/** Where the mid and late game begin, in whole minutes. */
export interface GamePhases {
  midFromMinute: number;
  lateFromMinute: number;
}

export type GameTime =
  | { kind: "whole" }
  | { kind: "early" }
  | { kind: "mid" }
  | { kind: "late" }
  /** Minutes `[fromMinute, toMinute)`; `toMinute` null runs to the end of the game. */
  | { kind: "custom"; fromMinute: number; toMinute: number | null };

/** How far back the lists and trends look; Trends' "last N games" applies within it. */
export type Recency = { kind: "all" } | { kind: "days"; count: number };

export const gameFilters = () => invoke<GameFilters>("game_filters");

/** Which side of the Live tab the build guide sits on. */
export type LiveAlign = "left" | "right";
export const liveAlign = () => invoke<LiveAlign>("live_align");
export const setLiveAlign = (align: LiveAlign) => invoke<void>("set_live_align", { align });
/** Losses in a row after which a break is suggested; 0 = never. */
export const tiltStreak = () => invoke<number>("tilt_streak");
export const setTiltStreak = (count: number) => invoke<void>("set_tilt_streak", { count });

/** One metric to work on over the next games. */
export interface FocusGoal {
  /** A key of `METRICS` in `trends.ts`. */
  metric: string;
  /** Games that ended after this count towards it. */
  sinceUnix: number;
  games: number;
}
export const focusGoal = () => invoke<FocusGoal | null>("focus_goal");
/** `null` clears the goal. */
export const setFocusGoal = (goal: FocusGoal | null) => invoke<void>("set_focus_goal", { goal });
/** A list's sort column (see `listSort.ts`) and direction. */
export interface ListSort {
  key: string;
  isDescending: boolean;
}
export type SortedList = "games" | "opponents";
export const listSorts = () => invoke<Record<SortedList, ListSort>>("list_sorts");
export const setListSort = (list: SortedList, sort: ListSort) => invoke<void>("set_list_sort", { list, sort });
export const setGameFilters = (filters: GameFilters) => invoke<void>("set_game_filters", { filters });

/** Workers by m:00. */
export interface WorkerTarget {
  minute: number;
  workers: number;
}

export interface MatchupTargets {
  /** E.g. "PvZ": the player's race first. */
  matchup: string;
  /** In time order. */
  targets: WorkerTarget[];
}

export const workerTargets = () => invoke<MatchupTargets[]>("worker_targets");
export const setWorkerTargets = (targets: MatchupTargets[]) => invoke<void>("set_worker_targets", { targets });

export interface DraftPlayer {
  playerId: number;
  name: string;
  race: string;
  /** Builds are filed by matchup, so the player's race must be known. */
  canDraft: boolean;
}

export interface BuildDraft {
  players: DraftPlayer[];
  playerId: number;
  matchup: string;
  /** Suggested; the user may change it before saving. */
  name: string;
  notes: string;
  steps: { atSeconds: number; text: string; isEstimated: boolean; supply: number | null }[];
}

/** `playerId` null: the page's player, else the first with a known race. */
export const draftBuildFromGame = (
  game: GameRef,
  playerId: number | null,
  cutoffSeconds: number,
  includeChrono: boolean,
) => invoke<BuildDraft>("draft_build_from_game", { game, playerId, cutoffSeconds, includeChrono });
/** Returns the new build's id, e.g. "PvT/hero-pvt-washout-le.toml". */
export const saveBuildFromGame = (
  game: GameRef,
  playerId: number,
  cutoffSeconds: number,
  includeChrono: boolean,
  name: string,
) => invoke<string>("save_build_from_game", { game, playerId, cutoffSeconds, includeChrono, name });

export interface OpponentRow {
  /** Account id, the opponent's identity across name changes. */
  toon: string;
  /** Name and clan tag in their latest game. */
  name: string;
  clanTag: string | null;
  /** Earlier names, newest first. */
  otherNames: string[];
  races: string[];
  games: number;
  /** Your wins and losses against them. */
  wins: number;
  losses: number;
  lastPlayedUnix: number;
  /** Their rating going into the latest 1v1 that recorded one. */
  mmr: number | null;
  /** Their most frequent opening tags. */
  commonTags: { name: string; games: number }[];
  note: string;
  labels: string[];
}

export interface OpponentGameRow {
  gameId: number;
  endedAtUnix: number;
  map: string;
  durationSeconds: number;
  /** Their name and race in that game. */
  name: string;
  race: string;
  /** Your result. */
  result: "Win" | "Loss" | "Tie" | "Undecided";
  matchup: string;
  tags: OpeningTag[];
}

export const listOpponents = () => invoke<OpponentRow[]>("list_opponents");
export const opponentGames = (toon: string) => invoke<OpponentGameRow[]>("opponent_games", { toon });
export const setOpponentNote = (toon: string, note: string) => invoke<void>("set_opponent_note", { toon, note });
export const setOpponentLabels = (toon: string, labels: string[]) =>
  invoke<void>("set_opponent_labels", { toon, labels });
export const opponentLabelsInUse = () => invoke<string[]>("opponent_labels_in_use");

export type OverlayCorner = "topLeft" | "topRight" | "bottomLeft" | "bottomRight";
export interface OverlaySettings {
  isEnabled: boolean;
  corner: OverlayCorner;
  /** The chosen screen's key; null means the largest screen. */
  screen: string | null;
  screens: { key: string; label: string }[];
  /** Why the overlay may not show above a full-screen game, when it may not. */
  placementNote: string | null;
}
export const overlaySettings = () => invoke<OverlaySettings>("overlay_settings");
export const setOverlaySettings = (isEnabled: boolean, corner: OverlayCorner, screen: string | null) =>
  invoke<OverlaySettings>("set_overlay_settings", { isEnabled, corner, screen });
/** Shows the overlay for a few seconds; `matchup` is the build to show outside a game. */
export const previewOverlay = (matchup: string | null) => invoke<void>("preview_overlay", { matchup });
export interface StreamSettings {
  isEnabled: boolean;
  port: number;
  /** How long a card shows. */
  seconds: number;
  showsOpponent: boolean;
  showsMmr: boolean;
  showsFigures: boolean;
  showsWentWell: boolean;
  showsCostYou: boolean;
  /** The session score page (`/session`). */
  isSessionEnabled: boolean;
  showsSessionMmr: boolean;
  showsSessionStreak: boolean;
  /** The opponent card page (`/opponent`). */
  isOpponentEnabled: boolean;
  /** The build panel page (`/build`). */
  isBuildEnabled: boolean;
}
export interface StreamSessionSummary {
  wins: number;
  losses: number;
  lastEndedUnix: number;
  /** Rating going into the newest 1v1 against the session's first; needs two. */
  mmrChange: number | null;
  streak: { isWin: boolean; count: number } | null;
}
export interface StreamStatus {
  settings: StreamSettings;
  /** The server's address while it runs; each page is a path under it. */
  address: string | null;
  /** Why the server isn't running although the card is on. */
  problem: string | null;
}
export const streamStatus = () => invoke<StreamStatus>("stream_status");
/** Fails, leaving the card off, when the port can't be opened. */
export const setStreamSettings = (settings: StreamSettings) =>
  invoke<StreamStatus>("set_stream_settings", { settings });
/** Whether it was shown: not while off, nor (outside a test) while a game is loading or played. */
export const setStreamSession = (session: StreamSessionSummary | null) =>
  invoke<void>("set_stream_session", { session });
export const showStreamCard = (png: Uint8Array, isTest: boolean) =>
  // As a plain array: invoke sends arguments as JSON, which has no byte arrays.
  invoke<boolean>("show_stream_card", { png: Array.from(png), isTest });
export interface ObsSettings {
  isEnabled: boolean;
  host: string;
  port: number;
  password: string;
  /** Empty: don't switch for that moment. */
  outOfGameScene: string;
  inGameScene: string;
  /** Empty: the in-game scene. */
  loadingScene: string;
  /** How long a game that ended stays on stream. */
  holdSeconds: number;
  switchesForReplays: boolean;
  /** Record each played game, from its loading screen until the hold after it ends. */
  recordsGames: boolean;
}
export interface ObsConnection {
  isConnected: boolean;
  /** The last thing that went wrong, until something works again. */
  problem: string | null;
}
export interface ObsStatus {
  settings: ObsSettings;
  connection: ObsConnection;
}
export const obsStatus = () => invoke<ObsStatus>("obs_status");
export const setObsSettings = (settings: ObsSettings) => invoke<ObsStatus>("set_obs_settings", { settings });
/** Connects with these settings, saved or not, and lists OBS's scenes. */
export const obsSceneNames = (settings: ObsSettings) => invoke<string[]>("obs_scene_names", { settings });
/** The file name of the OBS recording this app made of the game, if it's still there. */
export const gameRecording = (endedAtUnix: number, durationSeconds: number) =>
  invoke<string | null>("game_recording", { endedAtUnix, durationSeconds });
export const openGameRecording = (endedAtUnix: number, durationSeconds: number) =>
  invoke<void>("open_game_recording", { endedAtUnix, durationSeconds });
/** In the overlay window: it is being shown, so builds may have changed since it last was. */
export const onOverlayShown = (handler: (previewMatchup: string | null) => void): Promise<UnlistenFn> =>
  listen<{ previewMatchup: string | null }>("overlay-shown", (event) => handler(event.payload.previewMatchup));

export interface WinModelScores {
  /** 0.693 is a coin flip; lower is better. */
  logLoss: number;
  /** 0.25 is a coin flip; lower is better. */
  brier: number;
  /** Share of moments where the favourite went on to win. */
  accuracy: number;
}

export interface CalibrationBin {
  /** The favourite's chance from here to 10 points higher. */
  fromPercent: number;
  samples: number;
  predicted: number;
  actual: number;
}

/** The new model, the one it replaced and the lead alone, on the same held-out games. */
export interface WinModelComparison {
  fitted: WinModelScores;
  previous: WinModelScores;
  leadOnly: WinModelScores;
  calibration: CalibrationBin[];
}

export interface WinModelReport {
  trainedAtUnix: number;
  trainingGames: number;
  testGames: number;
  ownTestGames: number;
  test: WinModelComparison;
  ownTest: WinModelComparison | null;
}

export interface WinModelStatus {
  isCustom: boolean;
  /** A recalibrated model for inputs the app no longer uses: the built-in one stands in. */
  isOutdated: boolean;
  report: WinModelReport | null;
  trainingFolders: string[];
  minTrainingGames: number;
}

export const winModelStatus = () => invoke<WinModelStatus>("win_model_status");
/** Runs in the background; progress and the outcome come as library status. */
export const recalibrateWinModel = () => invoke<void>("recalibrate_win_model");
export const resetWinModel = () => invoke<void>("reset_win_model");
export const addTrainingFolder = (path: string) => invoke<void>("add_training_folder", { path });
export const removeTrainingFolder = (path: string) => invoke<void>("remove_training_folder", { path });
