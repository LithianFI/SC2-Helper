// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type GameKind = "played" | "observed" | "noOpponent";

export interface GameRow {
  id: number;
  owner: string;
  kind: GameKind;
  map: string;
  endedAtUnix: number;
  durationSeconds: number;
  matchup: string | null;
  race: string | null;
  result: "Win" | "Loss" | "Tie" | "Undecided" | null;
  supplyBlockedSeconds: number | null;
  chronoUsedPercent: number | null;
  probeIdlePercent: number | null;
}

export interface FolderInfo {
  toon: string;
  path: string;
}

export interface LibraryStatus {
  folders: FolderInfo[];
  isImporting: boolean;
  isWatching: boolean;
  imported: number;
  failed: number;
  lastError: string | null;
}

export const listGames = () => invoke<GameRow[]>("list_games");
export const libraryStatus = () => invoke<LibraryStatus>("library_status");

export const onLibraryChanged = (handler: (status: LibraryStatus) => void): Promise<UnlistenFn> =>
  listen<LibraryStatus>("library-changed", (event) => handler(event.payload));

export interface BuildStepRow {
  seconds: number;
  kind: "started" | "produced" | "researched";
  name: string;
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

export interface ChronoSummary {
  casts: number;
  castsAvailable: number;
  castsWasted: number;
  targets: [string, number][];
}

export interface GameDetail {
  map: string;
  endedAtUnix: number;
  durationSeconds: number;
  playerName: string;
  isOwner: boolean;
  race: string;
  result: "Win" | "Loss" | "Tie" | "Undecided";
  matchup: string;
  opponents: string[];
  build: BuildStepRow[];
  workersBuilt: number;
  series: StatsSeries;
  supplyBlocks: TimeRange[];
  probeGaps: TimeRange[];
  chrono: ChronoSummary | null;
}

export const gameDetail = (id: number) => invoke<GameDetail>("game_detail", { id });
