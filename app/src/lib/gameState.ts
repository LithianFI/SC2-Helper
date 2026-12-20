// The game page's game state: what a player had at one moment, read off their state entries.
import type { PlayerState, StateEntry } from "./api";

/** How many of one thing a player had, and how many more were being made. */
export interface StateCount {
  name: string;
  finished: number;
  inProgress: number;
}

export interface StateAt {
  supply: number;
  cap: number;
  workers: StateCount;
  /** From the last stats snapshot, up to ~7 s earlier; null before the first. */
  minerals: number | null;
  vespene: number | null;
  units: StateCount[];
  structures: StateCount[];
  /** Finished upgrades, and research under way (`inProgress` 1). */
  upgrades: StateCount[];
}

/** "Protoss Ground Weapons Level 2" → ["Protoss Ground Weapons", 2]. */
const LEVEL_PATTERN = /^(.*) Level (\d+)$/;

export function stateAt(player: PlayerState, seconds: number): StateAt {
  const present = player.entries.filter((entry) => isPresent(entry, seconds));
  const bank = lastAtOrBefore(player.bank, seconds, (snapshot) => snapshot.seconds);
  const workers = counts(present.filter((entry) => entry.kind === "worker"), seconds);
  return {
    supply: stepAt(player.supply, seconds),
    cap: stepAt(player.cap, seconds),
    workers: workers[0] ?? { name: workerName(player.race), finished: 0, inProgress: 0 },
    minerals: bank?.minerals ?? null,
    vespene: bank?.vespene ?? null,
    units: counts(present.filter((entry) => entry.kind === "unit"), seconds),
    structures: counts(present.filter((entry) => entry.kind === "structure"), seconds),
    upgrades: upgrades(present.filter((entry) => entry.kind === "upgrade"), seconds),
  };
}

function isPresent(entry: StateEntry, seconds: number): boolean {
  return entry.startedSeconds <= seconds && (entry.endedSeconds === null || entry.endedSeconds > seconds);
}

function isFinished(entry: StateEntry, seconds: number): boolean {
  return entry.finishedSeconds !== null && entry.finishedSeconds <= seconds;
}

/** By name, most first, then alphabetically. */
function counts(entries: StateEntry[], seconds: number): StateCount[] {
  const byName = new Map<string, StateCount>();
  for (const entry of entries) {
    const count = byName.get(entry.name) ?? { name: entry.name, finished: 0, inProgress: 0 };
    if (isFinished(entry, seconds)) count.finished += 1;
    else count.inProgress += 1;
    byName.set(entry.name, count);
  }
  return [...byName.values()].sort(
    (a, b) => b.finished + b.inProgress - (a.finished + a.inProgress) || a.name.localeCompare(b.name),
  );
}

/** Levelled upgrades show only their highest finished level and the one under way. */
function upgrades(entries: StateEntry[], seconds: number): StateCount[] {
  const shown = entries.filter((entry) => !isSuperseded(entry, entries, seconds));
  return shown.map((entry) => ({
    name: entry.name,
    finished: isFinished(entry, seconds) ? 1 : 0,
    inProgress: isFinished(entry, seconds) ? 0 : 1,
  }));
}

/** A finished level with a higher level of the same line also finished. */
function isSuperseded(entry: StateEntry, entries: StateEntry[], seconds: number): boolean {
  const match = LEVEL_PATTERN.exec(entry.name);
  if (match === null || !isFinished(entry, seconds)) return false;
  return entries.some((other) => {
    const otherMatch = LEVEL_PATTERN.exec(other.name);
    return otherMatch !== null && otherMatch[1] === match[1] && Number(otherMatch[2]) > Number(match[2]) && isFinished(other, seconds);
  });
}

/** The value of the last step at or before `seconds`; 0 before the first. */
function stepAt(steps: [number, number][], seconds: number): number {
  return lastAtOrBefore(steps, seconds, (step) => step[0])?.[1] ?? 0;
}

function lastAtOrBefore<T>(items: T[], seconds: number, time: (item: T) => number): T | null {
  let low = 0;
  let high = items.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (time(items[middle]) <= seconds) low = middle + 1;
    else high = middle;
  }
  return low > 0 ? items[low - 1] : null;
}

function workerName(race: string): string {
  return race === "Terran" ? "SCV" : race === "Zerg" ? "Drone" : "Probe";
}
