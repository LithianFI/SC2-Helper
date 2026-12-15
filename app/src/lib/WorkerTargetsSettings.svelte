<script lang="ts">
  import { untrack } from "svelte";
  import type { MatchupTargets, WorkerTarget } from "./api";

  /** `playedMatchups`: 1v1 matchups with own games, offered first. */
  let {
    targets,
    playedMatchups,
    onChange,
  }: { targets: MatchupTargets[]; playedMatchups: string[]; onChange: (next: MatchupTargets[]) => void } = $props();

  // Mirror `worker_targets.rs`.
  const MAX_TARGETS = 8;
  const MAX_MINUTE = 60;
  const MAX_WORKERS = 200;
  const RACES = ["P", "T", "Z"];
  const OPPONENTS = ["Z", "T", "P", "R"];
  const ALL_MATCHUPS = RACES.flatMap((race) => OPPONENTS.map((opponent) => `${race}v${opponent}`));
  const NEW_TARGET_STEP = { minutes: 2, workers: 16 };
  const FIRST_TARGET = { minute: 5, workers: 44 };

  /** Typed text, so a half-typed number doesn't apply. */
  interface Draft {
    minute: string;
    workers: string;
  }

  const targetsOf = (matchup: string) => targets.find((entry) => entry.matchup === matchup)?.targets ?? [];
  const toDrafts = (list: WorkerTarget[]) =>
    list.map((target) => ({ minute: String(target.minute), workers: String(target.workers) }));

  const options = $derived([...playedMatchups, ...ALL_MATCHUPS.filter((matchup) => !playedMatchups.includes(matchup))]);
  let matchup = $state(
    untrack(() => targets.find((entry) => entry.targets.length > 0)?.matchup ?? playedMatchups[0] ?? ALL_MATCHUPS[0]),
  );
  let drafts = $state<Draft[]>(untrack(() => toDrafts(targetsOf(matchup))));

  const wholeIn = (text: string, max: number) => {
    const value = Number(text.trim());
    return /^\d+$/.test(text.trim()) && value >= 1 && value <= max ? value : null;
  };
  const problem = $derived.by(() => {
    if (drafts.some((draft) => wholeIn(draft.minute, MAX_MINUTE) === null)) return `Minutes are 1 to ${MAX_MINUTE}.`;
    if (drafts.some((draft) => wholeIn(draft.workers, MAX_WORKERS) === null)) return `Workers are 1 to ${MAX_WORKERS}.`;
    const minutes = drafts.map((draft) => Number(draft.minute));
    return new Set(minutes).size === minutes.length ? null : "Each target needs its own minute.";
  });

  function pick(next: string) {
    matchup = next;
    drafts = toDrafts(targetsOf(next));
  }

  /** Saves the matchup's list once every row reads right. */
  function apply() {
    if (problem !== null) return;
    const list = drafts
      .map((draft) => ({ minute: Number(draft.minute), workers: Number(draft.workers) }))
      .sort((first, second) => first.minute - second.minute);
    onChange([...targets.filter((entry) => entry.matchup !== matchup), { matchup, targets: list }]);
  }

  function add() {
    const last = drafts.at(-1);
    drafts.push(
      last === undefined
        ? { minute: String(FIRST_TARGET.minute), workers: String(FIRST_TARGET.workers) }
        : {
            minute: String(Number(last.minute) + NEW_TARGET_STEP.minutes),
            workers: String(Number(last.workers) + NEW_TARGET_STEP.workers),
          },
    );
    apply();
  }

  function remove(index: number) {
    drafts.splice(index, 1);
    apply();
  }
</script>

<section class="panel">
  <h3 class="heading">Worker targets</h3>
  <label>
    Matchup
    <select value={matchup} onchange={(event) => pick(event.currentTarget.value)}>
      {#each options as option (option)}
        {@const count = targetsOf(option).length}
        <option value={option}>{option}{count > 0 ? ` (${count})` : ""}</option>
      {/each}
    </select>
  </label>
  {#each drafts as draft, index (index)}
    <div class="target">
      <input bind:value={draft.workers} onchange={apply} aria-label="Workers" class="number" />
      workers by minute
      <input bind:value={draft.minute} onchange={apply} aria-label="Minute" class="number" />
      <button class="icon" title="Remove target" aria-label="Remove target" onclick={() => remove(index)}>✕</button>
    </div>
  {/each}
  <div>
    <button onclick={add} disabled={drafts.length >= MAX_TARGETS || problem !== null}>Add target</button>
    {#if problem}<span class="error">{problem} Not saved until fixed.</span>{/if}
  </div>
  <p class="muted hint">
    Workers you aim to have by a time. The game page marks them on the Workers chart, and Trends shows how often
    you reach them.
  </p>
</section>

<style>
  section {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  label,
  .target {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .number {
    width: 3.5em;
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
