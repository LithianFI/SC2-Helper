// What the game page's minimap shows at a moment, read off the replay's marks (`MapView`).
import type { MapResource, MapStructure, MapUnit, MapView } from "./api";

/** A unit stays on the map this long after it was last seen; armies aren't recorded between
 * fights, so an older position would mislead. */
export const RECENT_SECONDS = 20;
/** A killed unit is marked where it died for this long. */
export const DEATH_SECONDS = 5;

export interface StructureAt {
  structure: MapStructure;
  isBuilding: boolean;
}

export interface UnitAt {
  playerId: number;
  x: number;
  y: number;
  /** Seconds since it was seen there. */
  age: number;
  hasDied: boolean;
}

export interface MapAt {
  structures: StructureAt[];
  units: UnitAt[];
  resources: MapResource[];
}

const isStanding = (started: number, ended: number | null, seconds: number) =>
  started <= seconds && (ended === null || seconds < ended);

export function mapAt(view: MapView, seconds: number): MapAt {
  return {
    structures: view.structures
      .filter((structure) =>
        isStanding(structure.startedSeconds, structure.endedSeconds, seconds),
      )
      .map((structure) => ({
        structure,
        isBuilding:
          structure.finishedSeconds === null ||
          seconds < structure.finishedSeconds,
      })),
    units: view.units
      .map((unit) => unitAt(unit, seconds))
      .filter((unit): unit is UnitAt => unit !== null),
    resources: view.resources.filter((resource) =>
      isStanding(0, resource.endedSeconds, seconds),
    ),
  };
}

/** Where the unit was last seen, if recently enough; a killed one where it died, briefly.
 * Workers are left out where they appeared: they'd crowd every base for no news. */
export function unitAt(unit: MapUnit, seconds: number): UnitAt | null {
  const ended = unit.endedSeconds;
  if (ended !== null && seconds >= ended) {
    const death = unit.sightings[unit.sightings.length - 1];
    const isFreshDeath =
      unit.wasKilled && death[0] === ended && seconds - ended < DEATH_SECONDS;
    return isFreshDeath
      ? {
          playerId: unit.playerId,
          x: death[1],
          y: death[2],
          age: seconds - ended,
          hasDied: true,
        }
      : null;
  }
  const first = unit.isWorker ? 1 : 0;
  let seen: [number, number, number] | null = null;
  for (
    let index = first;
    index < unit.sightings.length && unit.sightings[index][0] <= seconds;
    index++
  ) {
    seen = unit.sightings[index];
  }
  if (seen === null || seconds - seen[0] > RECENT_SECONDS) return null;
  return {
    playerId: unit.playerId,
    x: seen[1],
    y: seen[2],
    age: seconds - seen[0],
    hasDied: false,
  };
}
