const SECONDS_PER_MINUTE = 60;

/** `m:ss`, like the in-game clock. */
export function gameTime(seconds: number): string {
  const whole = Math.floor(seconds);
  const minutes = Math.floor(whole / SECONDS_PER_MINUTE);
  return `${minutes}:${String(whole % SECONDS_PER_MINUTE).padStart(2, "0")}`;
}

/** Reads `m:ss` back into seconds; null if it isn't that form. */
export function parseGameTime(text: string): number | null {
  const match = /^\s*(\d+):([0-5]\d)\s*$/.exec(text);
  return match ? Number(match[1]) * SECONDS_PER_MINUTE + Number(match[2]) : null;
}

const dateFormat = new Intl.DateTimeFormat(undefined, {
  year: "numeric",
  month: "short",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

export function endedAt(unixSeconds: number): string {
  return dateFormat.format(new Date(unixSeconds * 1000));
}

export function percent(value: number | null): string {
  return value === null ? "–" : `${Math.round(value)}%`;
}

export function seconds(value: number | null): string {
  return value === null ? "–" : `${Math.round(value)}s`;
}

/** Splits the game's internal names for display: `CyberneticsCore` → `Cybernetics Core`. */
export function unitName(internalName: string): string {
  return internalName.replace(/([a-z])([A-Z])/g, "$1 $2");
}
