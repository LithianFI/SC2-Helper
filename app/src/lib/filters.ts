// Which games the settings include. Games are always stored; this only filters what's shown.
import type { GameFilters, GameRow } from "./api";

/** "PvZ": one race letter a side. Team games read like "PPvTZ". */
const ONE_VS_ONE = /^.v.$/;

export const isOneVsOne = (matchup: string) => ONE_VS_ONE.test(matchup);

export function isIncluded(game: GameRow, filters: GameFilters): boolean {
  // Observed games have no matchup of the owner's; the Games tab's checkbox decides on those.
  if (game.matchup === null) return true;
  if (!isOneVsOne(game.matchup)) return filters.includeTeamGames;
  return !filters.hiddenMatchups.includes(game.matchup);
}
