// Where the game is in a build: shared by the Live tab's guide and the overlay so they never disagree.
import type { Build, BuildsView, Reminder } from "./api";
import { nextReminder } from "./reminders";

/** Steps due within this many seconds are highlighted as coming up. */
export const SOON_SECONDS = 20;
/** The next reminder shows from this long before it is due… */
const REMINDER_SHOWN_BEFORE_SECONDS = 30;
/** …until this long after, as "now". */
const REMINDER_SHOWN_AFTER_SECONDS = 5;

/** Whether the build is meant for the map; any build suits when no map is chosen. */
export const suitsMap = (build: Build, map: string | null) =>
  map === null || build.maps.length === 0 || build.maps.includes(map);

/** The matchup's builds for the map: those meant for it first, then those for any map.
 * Mirrors `build_choices` in `builds.rs`. */
export function buildChoices(view: BuildsView | null, matchup: string | null, map: string | null): Build[] {
  if (!view || !matchup) return [];
  const choices = view.builds.filter((build) => build.matchup === matchup && suitsMap(build, map));
  if (map === null) return choices;
  return [...choices.filter((build) => build.maps.length > 0), ...choices.filter((build) => build.maps.length === 0)];
}

/** The build for `matchup`: the one the live game loaded, else the one picked here, else the one
 * picked last, else the first that suits the map. */
export function chooseBuild(
  view: BuildsView | null,
  matchup: string | null,
  map: string | null,
  { liveId, pickedId }: { liveId?: string | null; pickedId?: string } = {},
): Build | null {
  const loaded = liveId ? view?.builds.find((build) => build.id === liveId) : undefined;
  if (loaded) return loaded;
  const choices = buildChoices(view, matchup, map);
  const id = pickedId ?? (matchup ? view?.selected[matchup] : undefined);
  return choices.find((choice) => choice.id === id) ?? choices[0] ?? null;
}

/** The step being done now: the last one whose time has come; -1 before the first or without a clock. */
export function currentStepIndex(build: Build | null, clock: number | null): number {
  if (!build || clock === null) return -1;
  // Steps are sorted by time, so the due ones are a prefix.
  return build.steps.filter((step) => step.atSeconds <= clock).length - 1;
}

/** The reminder to show now, from shortly before it is due until shortly after. */
export function upcomingReminder(
  reminders: Reminder[],
  clock: number | null,
): { reminder: Reminder; atSeconds: number } | null {
  if (clock === null) return null;
  const next = nextReminder(reminders, clock - REMINDER_SHOWN_AFTER_SECONDS);
  return next && next.atSeconds - clock <= REMINDER_SHOWN_BEFORE_SECONDS ? next : null;
}
