/** Sorting the Games and Opponents lists; keys mirror `settings.rs`. */
import type { GameRow, ListSort, OpponentRow } from "./api";

export interface SortOption {
  key: string;
  label: string;
  /** Which way a fresh pick of this key runs: newest or most first, names A–Z. */
  isDescendingFirst: boolean;
}

export const GAME_SORT_OPTIONS: SortOption[] = [
  { key: "date", label: "Date", isDescendingFirst: true },
  { key: "map", label: "Map", isDescendingFirst: false },
  { key: "opponent", label: "Opponent", isDescendingFirst: false },
  { key: "opponentRace", label: "Opponent race", isDescendingFirst: false },
];

export const OPPONENT_SORT_OPTIONS: SortOption[] = [
  { key: "recent", label: "Last played", isDescendingFirst: true },
  { key: "games", label: "Games", isDescendingFirst: true },
  { key: "name", label: "Name", isDescendingFirst: false },
  { key: "race", label: "Race", isDescendingFirst: false },
];

/** Until the saved choice loads, and whenever none is saved. */
export const NEWEST_FIRST: Record<"games" | "opponents", ListSort> = {
  games: { key: "date", isDescending: true },
  opponents: { key: "recent", isDescending: true },
};

type Compare<T> = (a: T, b: T) => number;

const byText = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base" });
/** The other side's race letters, e.g. "Z" from "PvZ"; empty for watched games. */
const opponentRaces = (game: GameRow) => game.matchup?.split("v")[1] ?? "";

const GAME_COMPARES: Record<string, Compare<GameRow>> = {
  date: (a, b) => a.endedAtUnix - b.endedAtUnix,
  map: (a, b) => byText(a.map, b.map),
  opponent: (a, b) => byText(a.opponentNames.join(", "), b.opponentNames.join(", ")),
  opponentRace: (a, b) => byText(opponentRaces(a), opponentRaces(b)),
};

const OPPONENT_COMPARES: Record<string, Compare<OpponentRow>> = {
  recent: (a, b) => a.lastPlayedUnix - b.lastPlayedUnix,
  games: (a, b) => a.games - b.games,
  name: (a, b) => byText(a.name, b.name),
  race: (a, b) => byText(a.races.join(", "), b.races.join(", ")),
};

/** Sorted by the key in its direction; ties (and an unknown key) newest first. */
function sortedBy<T>(rows: T[], sort: ListSort, compares: Record<string, Compare<T>>, newest: Compare<T>): T[] {
  const compare = compares[sort.key];
  const direction = sort.isDescending ? -1 : 1;
  return [...rows].sort((a, b) => (compare ? direction * compare(a, b) : 0) || -newest(a, b));
}

export const sortGames = (games: GameRow[], sort: ListSort) => sortedBy(games, sort, GAME_COMPARES, GAME_COMPARES.date);

export const sortOpponents = (opponents: OpponentRow[], sort: ListSort) =>
  sortedBy(opponents, sort, OPPONENT_COMPARES, OPPONENT_COMPARES.recent);
