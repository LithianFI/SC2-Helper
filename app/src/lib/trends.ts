// Per-game metrics for the Trends tab, and how to smooth them.
import type { GameRow } from "./api";
import { gameTime } from "./format";

export type MetricKey =
  | "mmr"
  | "supplyBlocked"
  | "chronoUsed"
  | "injectUptime"
  | "nexusIdle"
  | "larvaIdle"
  | "spendingQuotient"
  | "averageUnspent"
  | "workersAt6"
  | "workerTargets"
  | "incomeAt8"
  | "secondBase"
  | "thirdBase"
  | "fourthBase"
  | "firstUpgrade"
  | "secondLevelUpgrade"
  | "apm"
  | "armyTrade";

export interface TrendMetric {
  key: MetricKey;
  label: string;
  value: (game: GameRow) => number | null;
  format: (value: number) => string;
  /** Which direction is good, shown as a hint. */
  isHigherBetter: boolean;
  /** A standing, not a figure of play: summed up by its latest value, never compared with pros. */
  isRating?: boolean;
}

const checkpoint = (game: GameRow, minute: number) =>
  game.checkpoints.find((point) => point.minute === minute) ?? null;

const whole = (value: number) => String(Math.round(value));
const TRADE_DECIMALS = 2;
const PERCENT = 100;

/** Every metric by key; insertion order is the order they are shown in. */
export const METRICS: Record<MetricKey, TrendMetric> = {
  mmr: {
    key: "mmr",
    label: "MMR (1v1)",
    value: (game) => game.mmr,
    format: whole,
    isHigherBetter: true,
    isRating: true,
  },
  supplyBlocked: {
    key: "supplyBlocked",
    label: "Supply blocked (s)",
    value: (game) => game.supplyBlockedSeconds,
    format: whole,
    isHigherBetter: false,
  },
  chronoUsed: {
    key: "chronoUsed",
    label: "Chrono used (%)",
    value: (game) => game.chronoUsedPercent,
    format: whole,
    isHigherBetter: true,
  },
  injectUptime: {
    key: "injectUptime",
    label: "Inject uptime (%)",
    value: (game) => game.injectUptimePercent,
    format: whole,
    isHigherBetter: true,
  },
  // Keyed "nexusIdle" from before Terran had it: saved focus goals name the key.
  nexusIdle: {
    key: "nexusIdle",
    label: "Town hall idle (%)",
    value: (game) => game.probeIdlePercent,
    format: whole,
    isHigherBetter: false,
  },
  larvaIdle: {
    key: "larvaIdle",
    label: "Idle larva (%)",
    value: (game) => game.larvaIdlePercent,
    format: whole,
    isHigherBetter: false,
  },
  spendingQuotient: {
    key: "spendingQuotient",
    label: "Spending quotient",
    value: (game) => game.spendingQuotient,
    format: whole,
    isHigherBetter: true,
  },
  averageUnspent: {
    key: "averageUnspent",
    label: "Average unspent",
    value: (game) => game.averageUnspent,
    format: whole,
    isHigherBetter: false,
  },
  workersAt6: {
    key: "workersAt6",
    label: "Workers at 6:00",
    value: (game) => checkpoint(game, 6)?.workers ?? null,
    format: whole,
    isHigherBetter: true,
  },
  workerTargets: {
    key: "workerTargets",
    label: "Worker targets hit (%)",
    value: (game) => game.workerTargetsHitPercent,
    format: whole,
    isHigherBetter: true,
  },
  incomeAt8: {
    key: "incomeAt8",
    label: "Income at 8:00 (per min)",
    value: (game) => checkpoint(game, 8)?.income ?? null,
    format: whole,
    isHigherBetter: true,
  },
  secondBase: {
    key: "secondBase",
    label: "2nd base",
    value: (game) => game.secondBaseSeconds,
    format: gameTime,
    isHigherBetter: false,
  },
  thirdBase: {
    key: "thirdBase",
    label: "3rd base",
    value: (game) => game.thirdBaseSeconds,
    format: gameTime,
    isHigherBetter: false,
  },
  fourthBase: {
    key: "fourthBase",
    label: "4th base",
    value: (game) => game.fourthBaseSeconds,
    format: gameTime,
    isHigherBetter: false,
  },
  firstUpgrade: {
    key: "firstUpgrade",
    label: "+1 started",
    value: (game) => game.firstUpgradeSeconds,
    format: gameTime,
    isHigherBetter: false,
  },
  secondLevelUpgrade: {
    key: "secondLevelUpgrade",
    label: "+2 started",
    value: (game) => game.secondLevelUpgradeSeconds,
    format: gameTime,
    isHigherBetter: false,
  },
  apm: {
    key: "apm",
    label: "APM",
    value: (game) => game.apm,
    format: whole,
    isHigherBetter: true,
  },
  armyTrade: {
    key: "armyTrade",
    label: "Army trade (killed per lost)",
    value: (game) => game.armyTrade,
    format: (value) => value.toFixed(TRADE_DECIMALS),
    isHigherBetter: true,
  },
};

export const TREND_METRICS: TrendMetric[] = Object.values(METRICS);

/** Mean of the last `window` known values at each point; null until there is one. */
export function rollingAverage(values: (number | null)[], window: number): (number | null)[] {
  const recent: number[] = [];
  return values.map((value) => {
    if (value !== null) {
      recent.push(value);
      if (recent.length > window) recent.shift();
    }
    return recent.length === 0 ? null : recent.reduce((sum, item) => sum + item, 0) / recent.length;
  });
}

export function average(values: (number | null)[]): number | null {
  const known = values.filter((value): value is number => value !== null);
  return known.length === 0 ? null : known.reduce((sum, value) => sum + value, 0) / known.length;
}

/** Fewer pro games than this give no benchmark: a handful of replays isn't representative. */
export const MIN_BENCHMARK_GAMES = 5;

/** How pros did on a metric: the median, and the middle half of their games. */
export interface Benchmark {
  median: number;
  /** 25th and 75th percentile. */
  low: number;
  high: number;
}

const LOWER_QUARTILE = 0.25;
const MEDIAN = 0.5;
const UPPER_QUARTILE = 0.75;

/** Pros' spread of the metric over pro games in the given matchups; null if too few. */
export function benchmark(metric: TrendMetric, proRows: GameRow[], matchups: Set<string>): Benchmark | null {
  const values = proRows
    .filter((row) => row.matchup !== null && matchups.has(row.matchup))
    .map(metric.value)
    .filter((value): value is number => value !== null)
    .sort((first, second) => first - second);
  if (values.length < MIN_BENCHMARK_GAMES) return null;
  return {
    median: quantile(values, MEDIAN),
    low: quantile(values, LOWER_QUARTILE),
    high: quantile(values, UPPER_QUARTILE),
  };
}

/** Linear interpolation between the closest ranks; `sorted` must be ascending and non-empty. */
export function quantile(sorted: number[], fraction: number): number {
  const position = (sorted.length - 1) * fraction;
  const below = Math.floor(position);
  const above = Math.min(below + 1, sorted.length - 1);
  return sorted[below] + (sorted[above] - sorted[below]) * (position - below);
}

export type Comparison = "better" | "worse" | "same";

/** Same when the gap doesn't show in the metric's format (e.g. 1:38 vs 1:38.4). */
export function compare(metric: TrendMetric, value: number, reference: number): Comparison {
  if (metric.format(Math.abs(value - reference)) === metric.format(0)) return "same";
  const isAbove = value > reference;
  return isAbove === metric.isHigherBetter ? "better" : "worse";
}

/** `+12` / `−0:15` / `±0`: how far `value` is from `reference`, in the metric's own format. */
export function difference(metric: TrendMetric, value: number, reference: number): string {
  if (compare(metric, value, reference) === "same") return `±${metric.format(0)}`;
  const delta = value - reference;
  return `${delta < 0 ? "−" : "+"}${metric.format(Math.abs(delta))}`;
}

/** How `value` reads against the pros' median: `+12`, or for spending quotient, whose scale isn't
 * calibrated, `84% of pros`. */
export function proDelta(metric: TrendMetric, value: number, median: number): string {
  if (metric.key === "spendingQuotient") return `${Math.round((value / median) * PERCENT)}% of pros`;
  return difference(metric, value, median);
}

/** Worse than three in four pro games: past the pros' middle half on the bad side. */
export function isWorseThanMostPros(metric: TrendMetric, value: number, pro: Benchmark): boolean {
  return metric.isHigherBetter ? value < pro.low : value > pro.high;
}

/** Looks up pro benchmarks by metric and a single matchup, computing each once. */
export function benchmarkLookup(proRows: GameRow[]): (metric: TrendMetric, matchup: string | null) => Benchmark | null {
  const cache = new Map<string, Benchmark | null>();
  return (metric, matchup) => {
    if (matchup === null) return null;
    const key = `${metric.key}/${matchup}`;
    if (!cache.has(key)) cache.set(key, benchmark(metric, proRows, new Set([matchup])));
    return cache.get(key) ?? null;
  };
}

/** `20–50`: the pros' middle half. */
export function proRange(metric: TrendMetric, pro: Benchmark): string {
  return `${metric.format(pro.low)}–${metric.format(pro.high)}`;
}
