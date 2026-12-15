import type { Build, GameRecord } from "./api";

/** Maps of the user's own games, most recently played first. */
export const playedMaps = (records: GameRecord[]) => [
  ...new Set([...records].sort((a, b) => b.endedAtUnix - a.endedAtUnix).map((record) => record.map)),
];

/** `played` maps, then any only builds name, A–Z. */
export function knownMaps(builds: Build[], played: string[]): string[] {
  const named = builds.flatMap((build) => build.maps).sort((a, b) => a.localeCompare(b));
  return [...new Set([...played, ...named])];
}
