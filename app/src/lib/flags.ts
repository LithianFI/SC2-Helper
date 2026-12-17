// Which of a game's figures deserve attention: worse than most benchmark games in the matchup,
// or past a rough guide where there are too few to compare with.
import type { GameRow } from "./api";
import {
  MIN_BENCHMARK_GAMES,
  isWorseThanMostPros,
  proRange,
  type Benchmark,
  type MetricKey,
  type TrendMetric,
} from "./trends";

/** Rough guides for when there are too few pro games in the matchup to compare with. */
const FALLBACK_LIMITS: Partial<Record<MetricKey, number>> = {
  supplyBlocked: 30,
  chronoUsed: 50,
  injectUptime: 50,
  nexusIdle: 25,
  // About the worst quarter of Zergs in this library's own games; pros sit near 25.
  larvaIdle: 40,
};

export const FLAG_NOTE = "⚠ marks games worse than three in four pro games in the matchup.";

export type BenchmarkFor = (metric: TrendMetric, matchup: string | null) => Benchmark | null;

export interface Flag {
  /** Readable, for a tooltip. */
  reason: string;
  /** How far past the line, in widths of the pros' middle half (or of the rough guide): comparable
   * across metrics, so the worst games can be ranked. */
  severity: number;
}

/** Keeps a severity finite when the pros' middle half is a single value. */
const MIN_SCALE = 1;

/** Why the game's value deserves attention and how much, or null if it doesn't. */
export function flagOf(game: GameRow, metric: TrendMetric, proBenchmark: BenchmarkFor): Flag | null {
  const value = metric.value(game);
  if (value === null) return null;
  const pro = game.kind === "played" ? proBenchmark(metric, game.matchup) : null;
  if (pro !== null) {
    if (!isWorseThanMostPros(metric, value, pro)) return null;
    const excess = metric.isHigherBetter ? pro.low - value : value - pro.high;
    return {
      reason: `Worse than three in four pro ${game.matchup} games (their middle half: ${proRange(metric, pro)})`,
      severity: excess / Math.max(pro.high - pro.low, MIN_SCALE),
    };
  }
  const limit = FALLBACK_LIMITS[metric.key];
  if (limit === undefined || (metric.isHigherBetter ? value >= limit : value <= limit)) return null;
  const side = metric.isHigherBetter ? "Below" : "Above";
  return {
    reason: `${side} a rough guide of ${limit}; fewer than ${MIN_BENCHMARK_GAMES} pro games to compare with`,
    severity: Math.abs(value - limit) / Math.max(limit, MIN_SCALE),
  };
}

/** Why the game's value deserves attention, or null if it doesn't. */
export const flagReason = (game: GameRow, metric: TrendMetric, proBenchmark: BenchmarkFor): string | null =>
  flagOf(game, metric, proBenchmark)?.reason ?? null;
