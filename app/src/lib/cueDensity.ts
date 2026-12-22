// The spoken cues a build makes in a game, grouped as Live speaks them, to show where they crowd.

/** Mirrors `CUE_MERGE_SECONDS` in sc2-live: steps this close after another are spoken with it. */
export const CUE_MERGE_SECONDS = 4;
/** Cues closer together than this leave little time to act on one before the next. */
export const CROWDED_GAP_SECONDS = 8;

export interface SpokenStep {
  atSeconds: number;
  /** What its cue says. */
  spoken: string;
}

export interface Cue {
  atSeconds: number;
  /** As spoken: "Gate, Gas and Pylon". */
  phrase: string;
  /** Another cue comes within `CROWDED_GAP_SECONDS` before or after it. */
  isCrowded: boolean;
}

/** The cues for spoken steps in time order, merged as Live merges them. */
export function spokenCues(steps: SpokenStep[]): Cue[] {
  const groups: SpokenStep[][] = [];
  for (const step of steps) {
    const group = groups.at(-1);
    if (group && step.atSeconds <= group[0].atSeconds + CUE_MERGE_SECONDS) group.push(step);
    else groups.push([step]);
  }
  const times = groups.map((group) => group[0].atSeconds);
  return groups.map((group, index) => ({
    atSeconds: times[index],
    phrase: joinedPhrase(group.map((step) => step.spoken)),
    isCrowded:
      (index > 0 && times[index] - times[index - 1] < CROWDED_GAP_SECONDS) ||
      (index + 1 < times.length && times[index + 1] - times[index] < CROWDED_GAP_SECONDS),
  }));
}

/** Mirrors `joined_phrase` in sc2-live. */
function joinedPhrase(parts: string[]): string {
  if (parts.length <= 1) return parts[0] ?? "";
  return `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`;
}
