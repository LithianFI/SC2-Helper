// Where the player wins and loses: win rates of their played games, grouped by one aspect at a time.
import type { GameRow } from "./api";
import { gameTime } from "./format";
import { SESSION_GAP_SECONDS } from "./session";

export interface WinRateRow {
  label: string;
  wins: number;
  losses: number;
  /** Wins out of decided games, as a percentage; null with none decided. */
  percent: number | null;
}

export interface Breakdown {
  title: string;
  rows: WinRateRow[];
}

/** Lists of names (maps, openings) keep the most played; their tail has too few games to say much. */
const MAX_NAMED_ROWS = 8;
const PERCENT = 100;
const SECONDS_PER_MINUTE = 60;
/** Game length groups, from the start of each, in minutes. */
const LENGTH_MINUTES = [0, 8, 12, 16, 20];
/** First fight groups, from the start of each, in minutes. */
const FIGHT_MINUTES = [0, 4, 6, 8];
/** Games into a session; the last group takes every later game. */
const SESSION_POSITIONS = 5;

/** `games`: the played games to break down. `allPlayed`: every played game, newest first, to tell
 * how far into a session each was. */
export function breakdowns(games: GameRow[], allPlayed: GameRow[], showMatchups: boolean): Breakdown[] {
  const positions = sessionPositions(allPlayed);
  return [
    ...(showMatchups ? [named("Matchup", games, (game) => (game.matchup ? [game.matchup] : []))] : []),
    named("Map", games, (game) => [game.map]),
    named("Your opening", games, (game) => tagNames(game, true)),
    named("Opponent's opening", games, (game) => tagNames(game, false)),
    named("Your opening vs theirs", games, openingPairs),
    ordered("Game length", games, groupsOf(LENGTH_MINUTES), (game) => game.durationSeconds),
    ordered("First fight", games, groupsOf(FIGHT_MINUTES), (game) => game.firstFightSeconds, "No fight"),
    ordered(
      "Game of the session",
      games,
      sessionGroups(),
      (game) => positions.get(game.id) ?? null,
    ),
  ].filter((breakdown) => breakdown.rows.length > 0);
}

const tagNames = (game: GameRow, isOwn: boolean) =>
  game.tags.filter((tag) => tag.isOwn === isOwn).map((tag) => tag.name);

/** "Stargate vs Early pool": each of the player's opening tags against each of the opponent's. */
function openingPairs(game: GameRow): string[] {
  const theirs = tagNames(game, false);
  return tagNames(game, true).flatMap((own) => theirs.map((other) => `${own} vs ${other}`));
}

function tally(label: string, games: GameRow[]): WinRateRow {
  const wins = games.filter((game) => game.result === "Win").length;
  const losses = games.filter((game) => game.result === "Loss").length;
  return { label, wins, losses, percent: wins + losses > 0 ? (wins / (wins + losses)) * PERCENT : null };
}

/** One row per name a game has (a game with two opening tags counts under both), most played first. */
function named(title: string, games: GameRow[], namesOf: (game: GameRow) => string[]): Breakdown {
  const byName = new Map<string, GameRow[]>();
  for (const game of games) {
    for (const name of new Set(namesOf(game))) byName.set(name, [...(byName.get(name) ?? []), game]);
  }
  const rows = [...byName.entries()]
    .sort(([, first], [, second]) => second.length - first.length)
    .slice(0, MAX_NAMED_ROWS)
    .map(([name, group]) => tally(name, group));
  return { title, rows };
}

interface Group {
  label: string;
  /** Values from here up to the next group's start belong to this group. */
  from: number;
}

/** Groups in order; games without a value go under `missingLabel`, if given. */
function ordered(
  title: string,
  games: GameRow[],
  groups: Group[],
  valueOf: (game: GameRow) => number | null,
  missingLabel?: string,
): Breakdown {
  const rows = groups.map((group, index) => {
    const next = groups[index + 1]?.from ?? Infinity;
    const members = games.filter((game) => {
      const value = valueOf(game);
      return value !== null && value >= group.from && value < next;
    });
    return { members, row: tally(group.label, members) };
  });
  const missing = games.filter((game) => valueOf(game) === null);
  if (missingLabel !== undefined && missing.length > 0) rows.push({ members: missing, row: tally(missingLabel, missing) });
  return { title, rows: rows.filter(({ members }) => members.length > 0).map(({ row }) => row) };
}

/** Minute boundaries as groups labelled "Under 8:00", "8:00–12:00", "20:00+". */
function groupsOf(minutes: number[]): Group[] {
  return minutes.map((minute, index) => {
    const from = minute * SECONDS_PER_MINUTE;
    const next = minutes[index + 1];
    if (index === 0) return { label: `Under ${gameTime(next * SECONDS_PER_MINUTE)}`, from };
    if (next === undefined) return { label: `${gameTime(from)}+`, from };
    return { label: `${gameTime(from)}–${gameTime(next * SECONDS_PER_MINUTE)}`, from };
  });
}

function sessionGroups(): Group[] {
  return Array.from({ length: SESSION_POSITIONS }, (_, index) => {
    const position = index + 1;
    return { label: position === SESSION_POSITIONS ? `${position}th or later` : ordinal(position), from: position };
  });
}

const ORDINALS = ["1st", "2nd", "3rd"];
const ordinal = (position: number) => ORDINALS[position - 1] ?? `${position}th`;

/** How many games into its session each game was (1 = the first), by game id. A session is
 * games with at most a session gap between one's end and the next one's start. */
export function sessionPositions(playedNewestFirst: GameRow[]): Map<number, number> {
  const positions = new Map<number, number>();
  const oldestFirst = [...playedNewestFirst].reverse();
  oldestFirst.forEach((game, index) => {
    const previous = oldestFirst[index - 1];
    const start = game.endedAtUnix - game.durationSeconds;
    const isContinued = previous !== undefined && start - previous.endedAtUnix <= SESSION_GAP_SECONDS;
    positions.set(game.id, isContinued ? (positions.get(previous.id) ?? 0) + 1 : 1);
  });
  return positions;
}
