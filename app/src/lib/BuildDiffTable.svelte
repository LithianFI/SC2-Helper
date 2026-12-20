<script lang="ts">
  import type { BuildDiffRow } from "./api";
  import { gameTime } from "./format";

  /** Two builds lined up: the nth of each item on both sides, with how much later B was. */
  let { rows, colors }: { rows: BuildDiffRow[]; colors: string[] } = $props();

  /** A gap this large stands out from ordinary drift. */
  const NOTABLE_GAP_SECONDS = 15;

  // Units outnumber everything else past the opening, so they start hidden.
  let isShowingUnits = $state(false);
  const shown = $derived(isShowingUnits ? rows : rows.filter((row) => row.kind !== "unit"));

  function time(start: BuildDiffRow["a"]): string {
    if (start === null) return "–";
    return `${start.isEstimated ? "≈" : ""}${gameTime(start.seconds)}`;
  }

  function gap(row: BuildDiffRow): number | null {
    return row.a === null || row.b === null ? null : row.b.seconds - row.a.seconds;
  }

  function gapText(row: BuildDiffRow): string {
    const seconds = gap(row);
    if (seconds === null) return row.a === null ? "only B" : "only A";
    const rounded = Math.round(seconds);
    return rounded > 0 ? `+${rounded}s` : rounded < 0 ? `−${-rounded}s` : "0";
  }
</script>

<label class="units">
  <input type="checkbox" bind:checked={isShowingUnits} />
  Units too
</label>
<table class="data-table">
  <thead>
    <tr>
      <th>Item</th>
      <th class="num" style:color={colors[0]}>A</th>
      <th class="num" style:color={colors[1]}>B</th>
      <th class="num" title="How much later B started it (− earlier)">B vs A</th>
    </tr>
  </thead>
  <tbody>
    {#each shown as row, index (index)}
      {@const seconds = gap(row)}
      <tr class={row.kind} class:only={seconds === null}>
        <td>{row.name}</td>
        <td class="num">{@render start(row.a)}</td>
        <td class="num">{@render start(row.b)}</td>
        <td class="num gap" class:notable={seconds !== null && Math.abs(seconds) >= NOTABLE_GAP_SECONDS}>
          {gapText(row)}
        </td>
      </tr>
    {:else}
      <tr><td class="muted" colspan="4">No build recorded</td></tr>
    {/each}
  </tbody>
</table>

{#snippet start(side: BuildDiffRow["a"])}
  {#if side !== null}<span class="supply" title="Supply when it started">{side.supply}</span>{/if}
  {time(side)}
{/snippet}

<style>
  .units {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-2) 0;
  }
  .research td:first-child {
    color: var(--accent);
  }
  .supply {
    color: var(--muted);
    margin-right: var(--space-1);
  }
  .gap {
    color: var(--muted);
    white-space: nowrap;
  }
  .gap.notable {
    color: var(--warn);
  }
  .only td {
    font-style: italic;
  }
</style>
