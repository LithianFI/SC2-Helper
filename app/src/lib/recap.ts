// The latest game's key figures against the player's own recent games, for the Games tab.
import type { GameRow } from "./api";
import { flagOf, type BenchmarkFor } from "./flags";
import { METRICS, average, compare, difference, type Comparison, type MetricKey, type TrendMetric } from "./trends";

/** How many earlier games in the matchup the latest is compared with. */
export const RECAP_WINDOW = 20;
/** Fewer earlier games than this give no average: a handful isn't "usual". */
export const RECAP_MIN_GAMES = 5;
/** Keeps relative gaps finite when the average is near zero (e.g. 0 s supply blocked). */
const MIN_SCALE = 1;
/** A figure this close to the average (as a share of it) isn't what went well or badly: 85 s
 * against a usual 87 s topped "best" only because those times barely vary. */
const MIN_RELATIVE_GAP = 0.1;

export interface RecapFigure {
  label: string;
  metric: TrendMetric;
  value: string;
  /** Null when too few earlier games have this figure. */
  average: string | null;
  /** Worse than three in four pro games in the matchup (or past the rough guide). */
  isPastPros: boolean;
  delta: string | null;
  verdict: Comparison | null;
}

export interface Recap {
  game: GameRow;
  /** Earlier played games in the matchup the averages come from. */
  earlierCount: number;
  figures: RecapFigure[];
  best: RecapFigure | null;
  worst: RecapFigure | null;
}

export interface CardFigure {
  label: string;
  metric: TrendMetric;
  unit: string;
}

/** Short names and units for figures on cards (latest game, session), where a value carries its unit. */
const CARD_FIGURES: Partial<Record<MetricKey, { label: string; unit: string }>> = {
  supplyBlocked: { label: "Supply blocked", unit: "s" },
  chronoUsed: { label: "Chrono used", unit: "%" },
  injectUptime: { label: "Inject uptime", unit: "%" },
  nexusIdle: { label: "Town hall idle", unit: "%" },
  larvaIdle: { label: "Idle larva", unit: "%" },
  workersAt6: { label: "Workers at 6:00", unit: "" },
  incomeAt8: { label: "Income at 8:00", unit: "/min" },
  secondBase: { label: "2nd base", unit: "" },
  thirdBase: { label: "3rd base", unit: "" },
  spendingQuotient: { label: "Spending quotient", unit: "" },
};

/** The card figures for these metrics, in this order. */
export function cardFigures(keys: MetricKey[]): CardFigure[] {
  return keys.map((key) => {
    const card = CARD_FIGURES[key];
    if (!card) throw new Error(`no card label for ${key}`);
    return { ...card, metric: METRICS[key] };
  });
}

/** Shown in this order; chrono or inject, whichever the game has. */
const FIGURES = cardFigures([
  "supplyBlocked",
  "chronoUsed",
  "injectUptime",
  "nexusIdle",
  "larvaIdle",
  "workersAt6",
  "incomeAt8",
  "secondBase",
  "thirdBase",
]);

interface Scored {
  figure: RecapFigure;
  /** Signed gap relative to the average; positive is better. */
  score: number;
}

/** `games` newest first, as the Games tab has them; null without a played game. */
export function latestGameRecap(games: GameRow[], proBenchmark: BenchmarkFor): Recap | null {
  const index = games.findIndex((game) => game.kind === "played");
  if (index === -1) return null;
  const game = games[index];
  const earlier = games
    .slice(index + 1)
    .filter((other) => other.kind === "played" && other.matchup === game.matchup)
    .slice(0, RECAP_WINDOW);
  const scored = FIGURES.flatMap(({ label, metric, unit }) =>
    scoreFigure(label, metric, unit, game, earlier, proBenchmark),
  );
  return {
    game,
    earlierCount: earlier.length,
    figures: scored.map((item) => item.figure),
    best: extreme(scored, "better"),
    worst: extreme(scored, "worse"),
  };
}

/** None when the game lacks the figure; no comparison when too few earlier games have it. */
function scoreFigure(
  label: string,
  metric: TrendMetric,
  unit: string,
  game: GameRow,
  earlier: GameRow[],
  proBenchmark: BenchmarkFor,
): Scored[] {
  const value = metric.value(game);
  if (value === null) return [];
  const known = earlier.map(metric.value).filter((other): other is number => other !== null);
  const usual = known.length < RECAP_MIN_GAMES ? null : average(known);
  const format = (number: number) => `${metric.format(number)}${unit}`;
  const figure: RecapFigure = {
    label,
    metric,
    value: format(value),
    average: usual === null ? null : format(usual),
    delta: usual === null ? null : `${difference(metric, value, usual)}${unit}`,
    verdict: usual === null ? null : compare(metric, value, usual),
    isPastPros: flagOf(game, metric, proBenchmark) !== null,
  };
  if (usual === null) return [{ figure, score: 0 }];
  const relative = (value - usual) / Math.max(Math.abs(usual), MIN_SCALE);
  return [{ figure, score: metric.isHigherBetter ? relative : -relative }];
}

/** The figure furthest on the given side of its average, if any is clearly on that side. */
function extreme(scored: Scored[], side: "better" | "worse"): RecapFigure | null {
  const candidates = scored.filter(
    (item) => item.figure.verdict === side && Math.abs(item.score) >= MIN_RELATIVE_GAP,
  );
  if (candidates.length === 0) return null;
  const pick = candidates.reduce((most, item) =>
    side === "better" ? (item.score > most.score ? item : most) : item.score < most.score ? item : most,
  );
  return pick.figure;
}
