<script lang="ts">
  import { onMount } from "svelte";
  import type { BuildStepRow, StepCheck } from "./api";
  import { gameTime } from "./format";
  import { groupRepeats, lastStartedIndex, mergePlan, rowSeconds, stepRow, type MergedRow } from "./planMerge";

  /** One player's build, in time order, repeats started together as one row and each minute
   * marked. With `checks` (a planned build checked against this one), matched steps show their
   * planned time and how far off they were. With `cursorSeconds`, steps after that moment are
   * dimmed and the last one started is marked and scrolled to. */
  let {
    steps,
    checks = null,
    cursorSeconds = null,
  }: { steps: BuildStepRow[]; checks?: StepCheck[] | null; cursorSeconds?: number | null } = $props();

  const SECONDS_PER_MINUTE = 60;

  const rows: MergedRow[] = $derived(
    groupRepeats(checks === null ? steps.map((step) => stepRow(step)) : mergePlan(steps, checks)),
  );
  const nowIndex = $derived(cursorSeconds === null ? -1 : lastStartedIndex(rows, cursorSeconds));
  const hasPlan = $derived(checks !== null && checks.length > 0);
  const columns = $derived(hasPlan ? 5 : 3);

  /** The minute a row starts in, when it's the first row of that minute (past the first). */
  function newMinute(index: number): number | null {
    const minute = Math.floor(rowSeconds(rows[index]) / SECONDS_PER_MINUTE);
    if (minute === 0) return null;
    const previous = index === 0 ? 0 : Math.floor(rowSeconds(rows[index - 1]) / SECONDS_PER_MINUTE);
    return index === 0 || minute > previous ? minute : null;
  }

  let body: HTMLTableSectionElement | undefined = $state();

  onMount(() => {
    body?.querySelector(".now")?.scrollIntoView({ block: "center" });
  });
</script>

<table>
  {#if hasPlan}
    <thead>
      <tr>
        <th colspan="2">Time</th>
        <th>Step</th>
        <th class="right" title="Time (and supply) in the planned build">Plan</th>
        <th class="right">Difference</th>
      </tr>
    </thead>
  {/if}
  <tbody bind:this={body}>
    {#each rows as row, index (index)}
      {@const isFuture = cursorSeconds !== null && rowSeconds(row) > cursorSeconds}
      {@const minute = newMinute(index)}
      {#if minute !== null}
        <tr class="minute" class:future={isFuture}><td colspan={columns}><span>{minute}:00</span></td></tr>
      {/if}
      {#if row.kind === "step"}
        {@const step = row.step}
        <tr class={step.kind} class:future={isFuture} class:now={index === nowIndex}>
          <td class="time" title={step.isEstimated ? "Estimated from when it finished" : "Started"}
            >{step.isEstimated ? "≈" : ""}{gameTime(step.seconds)}</td
          >
          <td class="supply" title={step.supply === null ? "" : "Supply when it started"}>{step.supply ?? ""}</td>
          <td class="name">
            {step.name}{#if row.count > 1}<span class="count">×{row.count}</span>{/if}
            {#if step.finishedSeconds !== null}
              <span class="done" title="Finished"
                >done {gameTime(step.finishedSeconds)}{row.lastFinishedSeconds === null ||
                gameTime(row.lastFinishedSeconds) === gameTime(step.finishedSeconds)
                  ? ""
                  : `–${gameTime(row.lastFinishedSeconds)}`}</span
              >
            {/if}
          </td>
          {#if hasPlan}{@render planCells(row.plan)}{/if}
        </tr>
      {:else}
        <tr class="plan-only" class:future={isFuture} class:now={index === nowIndex}>
          <td class="time">{row.plan.difference === "missed" ? "–" : gameTime(row.seconds)}</td>
          <td class="supply"></td>
          <td class="name" title="In the planned build">{row.text}</td>
          {@render planCells(row.plan)}
        </tr>
      {/if}
    {:else}
      <tr><td class="muted">No build recorded</td></tr>
    {/each}
  </tbody>
</table>

{#snippet planCells(plan: MergedRow["plan"])}
  {#if plan === null}
    <td></td><td></td>
  {:else}
    <td class="planned">
      {#if plan.plannedSupply !== null}<span class="plan-supply">{plan.plannedSupply}</span>{/if}{gameTime(plan.plannedSeconds)}
    </td>
    <td class="difference {plan.tone}">
      {plan.difference}{#if plan.partial}<span class="bad"> ({plan.partial})</span>{/if}
    </td>
  {/if}
{/snippet}

<style>
  table {
    border-collapse: collapse;
    width: 100%;
  }
  th {
    padding: 2px 0 4px;
    text-align: left;
    font-weight: normal;
    font-size: 12px;
    color: var(--muted);
    border-bottom: 1px solid var(--border);
  }
  td {
    padding: 2px 0;
  }
  .right {
    text-align: right;
  }
  .time {
    width: 56px;
    padding-left: 4px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .supply {
    width: 32px;
    font-variant-numeric: tabular-nums;
  }
  .count {
    margin-left: 0.3em;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .done {
    margin-left: var(--space-2);
    font-size: 12px;
  }
  .researched .done {
    color: var(--accent);
  }
  .done,
  .planned,
  .difference {
    text-align: right;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .planned,
  .difference {
    width: 88px;
  }
  .plan-supply {
    margin-right: var(--space-1);
  }
  /* Casts are many; quieter than the build itself. */
  .chrono .name {
    color: var(--muted);
  }
  .plan-only .name {
    color: var(--muted);
    font-style: italic;
  }
  .difference.ok {
    color: var(--text);
  }
  .difference.early {
    color: var(--win);
  }
  .difference.late {
    color: var(--warn);
  }
  .difference.bad,
  .bad {
    color: var(--loss);
  }
  .future {
    opacity: 0.45;
  }
  /* A thin rule with the minute on it, so two builds side by side compare by time. */
  .minute td {
    padding: 6px 0 2px;
  }
  .minute span {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .minute span::after {
    content: "";
    flex: 1;
    border-top: 1px solid var(--row-divider);
  }
  .now td {
    background: var(--row-hover);
  }
  .now td:first-child {
    box-shadow: inset 2px 0 0 var(--accent);
  }
</style>
