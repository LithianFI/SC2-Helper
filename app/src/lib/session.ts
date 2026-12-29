// The latest playing session: games played close together, how they went, and a nudge to take a
// break after a losing streak.
import type { GameRow, StreamSessionSummary } from "./api";
import { RECAP_MIN_GAMES, cardFigures } from "./recap";
import { average, compare, difference, type Comparison, type TrendMetric } from "./trends";

/** A longer pause between two games starts a new session. */
export const SESSION_GAP_SECONDS = 60 * 60;
/** Sessions are compared with up to this many played games before them. */
export const SESSION_BASELINE_GAMES = 50;
/** Losses in a row that suggest a break, unless the setting says otherwise; 0 turns it off. */
export const DEFAULT_TILT_STREAK = 3;
export const MAX_TILT_STREAK = 10;
/** A single game is the Latest game card's job. */
const MIN_SESSION_GAMES = 2;

export interface SessionFigure {
  label: string;
  value: string;
  usual: string | null;
  delta: string | null;
  verdict: Comparison | null;
}

export interface Streak {
  result: "Win" | "Loss";
  count: number;
}

export interface Session {
  /** Newest first. */
  games: GameRow[];
  wins: number;
  losses: number;
  startUnix: number;
  endUnix: number;
  playedSeconds: number;
  /** The last game ended less than a session gap ago, so more may follow. */
  isOngoing: boolean;
  streak: Streak | null;
  /** Earlier played games the figures are compared with. */
  baselineCount: number;
  figures: SessionFigure[];
  shouldSuggestBreak: boolean;
}

/** Macro habits that hold across matchups; chrono or inject, whichever the games have. */
const FIGURES = cardFigures([
  "supplyBlocked",
  "chronoUsed",
  "injectUptime",
  "nexusIdle",
  "larvaIdle",
  "workersAt6",
  "spendingQuotient",
]);

const startOf = (game: GameRow) => game.endedAtUnix - game.durationSeconds;

/** `games` newest first, as the Games tab has them; null without a session of two or more games. */
export function latestSession(games: GameRow[], nowUnix: number, tiltStreak: number): Session | null {
  const played = games.filter((game) => game.kind === "played");
  const length = sessionLength(played);
  if (length < MIN_SESSION_GAMES) return null;
  const session = played.slice(0, length);
  const baseline = played.slice(length, length + SESSION_BASELINE_GAMES);
  const isOngoing = nowUnix - session[0].endedAtUnix < SESSION_GAP_SECONDS;
  const streak = currentStreak(session);
  return {
    games: session,
    wins: session.filter((game) => game.result === "Win").length,
    losses: session.filter((game) => game.result === "Loss").length,
    startUnix: startOf(session[length - 1]),
    endUnix: session[0].endedAtUnix,
    playedSeconds: session.reduce((sum, game) => sum + game.durationSeconds, 0),
    isOngoing,
    streak,
    baselineCount: baseline.length,
    figures: FIGURES.flatMap(({ label, metric, unit }) => figure(label, metric, unit, session, baseline)),
    shouldSuggestBreak:
      isOngoing && tiltStreak > 0 && streak?.result === "Loss" && streak.count >= tiltStreak,
  };
}

/** The latest session in short, for the stream's session page; null without played games. The app
 * decides when it's over (`SESSION_GAP_SECONDS`, mirrored there). */
export function streamSessionSummary(games: GameRow[]): StreamSessionSummary | null {
  const played = games.filter((game) => game.kind === "played");
  if (played.length === 0) return null;
  const session = played.slice(0, sessionLength(played));
  const rated = session.filter((game) => game.mmr !== null);
  const streak = currentStreak(session);
  return {
    wins: session.filter((game) => game.result === "Win").length,
    losses: session.filter((game) => game.result === "Loss").length,
    lastEndedUnix: session[0].endedAtUnix,
    mmrChange: rated.length >= 2 ? (rated[0].mmr ?? 0) - (rated[rated.length - 1].mmr ?? 0) : null,
    streak: streak && { isWin: streak.result === "Win", count: streak.count },
  };
}

/** How many of the newest games belong to the latest session. */
function sessionLength(played: GameRow[]): number {
  let length = Math.min(played.length, 1);
  while (length < played.length && startOf(played[length - 1]) - played[length].endedAtUnix <= SESSION_GAP_SECONDS) {
    length += 1;
  }
  return length;
}

/** Wins or losses in a row up to the newest game; a tie or undecided game ends it. */
function currentStreak(session: GameRow[]): Streak | null {
  const result = session[0].result;
  if (result !== "Win" && result !== "Loss") return null;
  const different = session.findIndex((game) => game.result !== result);
  return { result, count: different === -1 ? session.length : different };
}

/** None when no session game has the figure. */
function figure(
  label: string,
  metric: TrendMetric,
  unit: string,
  session: GameRow[],
  baseline: GameRow[],
): SessionFigure[] {
  const value = average(session.map(metric.value));
  if (value === null) return [];
  const known = baseline.map(metric.value).filter((other): other is number => other !== null);
  const usual = known.length < RECAP_MIN_GAMES ? null : average(known);
  const format = (number: number) => `${metric.format(number)}${unit}`;
  return [
    {
      label,
      value: format(value),
      usual: usual === null ? null : format(usual),
      delta: usual === null ? null : `${difference(metric, value, usual)}${unit}`,
      verdict: usual === null ? null : compare(metric, value, usual),
    },
  ];
}
