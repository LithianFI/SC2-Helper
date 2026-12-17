/** 1v1 matchups from the player's side, e.g. "PvZ". */

/** Playable races; Protoss first, as the app started with it. */
export const RACE_LETTERS = ["P", "T", "Z"];
/** Opponent races a build can be for; R is a Random opponent, whose race is unknown at the start. */
export const BUILD_OPPONENT_LETTERS = ["Z", "T", "P", "R"];

export const matchupsFor = (race: string, opponents: string[] = BUILD_OPPONENT_LETTERS) =>
  opponents.map((opponent) => `${race}v${opponent}`);

/** Every matchup a build or worker target can be for. */
export const BUILD_MATCHUPS = RACE_LETTERS.flatMap((race) => matchupsFor(race));
/** Every matchup a replay can have: a Random player's race is known by then. */
export const REPLAY_MATCHUPS = RACE_LETTERS.flatMap((race) => matchupsFor(race, RACE_LETTERS));

/** "PvZ" → "PvR": the same side against a Random opponent, whose builds fit any opponent race. */
export const versusRandom = (matchup: string) => `${matchup.split("v")[0]}vR`;
