// Which games the settings include. Games are always stored; this only filters what's shown.
import type { GameFilters, GameRow, Recency } from "./api";

/** "PvZ": one race letter a side. Team games read like "PPvTZ". */
const ONE_VS_ONE = /^.v.$/;

export const isOneVsOne = (matchup: string) => ONE_VS_ONE.test(matchup);

export function isIncluded(game: GameRow, filters: GameFilters): boolean {
  // Observed games have no matchup of the owner's; the Games tab's checkbox decides on those.
  if (game.matchup === null) return true;
  if (!isOneVsOne(game.matchup)) return filters.includeTeamGames;
  return !filters.hiddenMatchups.includes(game.matchup);
}

const SECONDS_PER_DAY = 86400;

/** The games the settings include, newest first like `games`. */
export function includedGames(games: GameRow[], filters: GameFilters, nowUnix: number): GameRow[] {
  const recency = filters.recency;
  const cutoff = recency.kind === "days" ? nowUnix - recency.count * SECONDS_PER_DAY : null;
  return games.filter((game) => isIncluded(game, filters) && (cutoff === null || game.endedAtUnix >= cutoff));
}

/** E.g. "last 30 days"; `null` for all time. */
export function recencyLabel(recency: Recency): string | null {
  if (recency.kind === "all") return null;
  return `last ${recency.count} day${recency.count === 1 ? "" : "s"}`;
}

/** What the settings leave out, e.g. ["last 30 days", "PvT hidden"]; empty when they hold nothing back
 * beyond the default of 1v1 only. */
export function settingsFilterParts(filters: GameFilters): string[] {
  const parts: string[] = [];
  const range = recencyLabel(filters.recency);
  if (range !== null) parts.push(range);
  if (filters.hiddenMatchups.length > 0) parts.push(`${[...filters.hiddenMatchups].sort().join(", ")} hidden`);
  return parts;
}
