// Worker count targets per matchup ("44 workers by 5:00"), and how a game did against them.
import type { MinuteRow, WorkerTarget } from "./api";

const SECONDS_PER_MINUTE = 60;
/** Every 1v1 starts with this many workers. */
const STARTING_WORKERS = 12;
const PERCENT = 100;

export interface TargetResult {
  target: WorkerTarget;
  /** Workers at the target's minute; null if the game ended before it. */
  workers: number | null;
}

/** Workers at each target's m:00, from the game's per-minute counts (minute m−1 ends at m:00). */
export function targetResults(minutes: MinuteRow[], durationSeconds: number, targets: WorkerTarget[]): TargetResult[] {
  return targets.map((target) => ({
    target,
    workers: durationSeconds >= target.minute * SECONDS_PER_MINUTE ? (minutes[target.minute - 1]?.workers ?? null) : null,
  }));
}

export const isHit = (result: TargetResult) => result.workers !== null && result.workers >= result.target.workers;

/** Share of the targets the game lasted to that it reached; null if it lasted to none. */
export function hitPercent(results: TargetResult[]): number | null {
  const reached = results.filter((result) => result.workers !== null);
  return reached.length === 0 ? null : (reached.filter(isHit).length / reached.length) * PERCENT;
}

/** The target as a line over `seconds`: straight from the starting workers through each target,
 * nothing after the last. */
export function targetLine(seconds: number[], targets: WorkerTarget[]): (number | null)[] {
  if (targets.length === 0) return seconds.map(() => null);
  const points = [{ at: 0, workers: STARTING_WORKERS }].concat(
    targets.map((target) => ({ at: target.minute * SECONDS_PER_MINUTE, workers: target.workers })),
  );
  return seconds.map((second) => {
    const next = points.findIndex((point) => point.at >= second);
    if (next === -1) return null;
    if (next === 0) return points[0].workers;
    const [from, to] = [points[next - 1], points[next]];
    return from.workers + ((to.workers - from.workers) * (second - from.at)) / (to.at - from.at);
  });
}
