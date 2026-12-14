// Failures as the user sees them: what didn't work, in plain words, with the technical detail kept
// for reporting bugs.

export interface Failure {
  /** E.g. "Could not save the note." */
  summary: string;
  /** The error itself, as the backend or browser gave it. */
  detail: string;
}

export function describeFailure(summary: string, error: unknown): Failure {
  return { summary, detail: error instanceof Error ? error.message : String(error) };
}
