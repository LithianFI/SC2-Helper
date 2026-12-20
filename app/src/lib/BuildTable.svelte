<script lang="ts">
  import type { BuildStepRow } from "./api";
  import { gameTime } from "./format";

  /** One player's build, in time order, as the game page shows it. */
  let { steps }: { steps: BuildStepRow[] } = $props();
</script>

<table>
  <tbody>
    {#each steps as step, index (index)}
      <tr class={step.kind}>
        <td class="time" title={step.isEstimated ? "Estimated from when it finished" : "Started"}
          >{step.isEstimated ? "≈" : ""}{gameTime(step.seconds)}</td
        >
        <td class="supply" title={step.supply === null ? "" : "Supply when it started"}>{step.supply ?? ""}</td>
        <td>{step.name}</td>
        <td class="done" title="Finished">
          {step.finishedSeconds === null ? "" : `done ${gameTime(step.finishedSeconds)}`}
        </td>
      </tr>
    {:else}
      <tr><td class="muted">No build recorded</td></tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td {
    padding: 2px 0;
  }
  .time {
    width: 52px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .supply {
    width: 32px;
    font-variant-numeric: tabular-nums;
  }
  .researched td:last-child {
    color: var(--accent);
  }
  .done {
    text-align: right;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  /* Casts are many; quieter than the build itself. */
  .chrono td:last-child {
    color: var(--muted);
  }
</style>
