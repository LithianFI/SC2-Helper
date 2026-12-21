<script lang="ts">
  import type { Breakdown } from "./winRates";

  /** Win rates grouped one way per panel: by map, opening, game length… */
  let { breakdowns }: { breakdowns: Breakdown[] } = $props();

  /** Fewer decided games than this make a percentage more noise than signal; shown dimmed. */
  const FEW_GAMES = 5;
</script>

<div class="grid">
  {#each breakdowns as breakdown (breakdown.title)}
    <section class="panel">
      <h3 class="heading">{breakdown.title}</h3>
      <table>
        <tbody>
          {#each breakdown.rows as row (row.label)}
            {@const decided = row.wins + row.losses}
            <tr class:few={decided < FEW_GAMES} title={decided < FEW_GAMES ? "Few games: take with a grain of salt" : undefined}>
              <td class="label" title={row.label}>{row.label}</td>
              <td class="record"><span class="win">{row.wins}</span>–<span class="loss">{row.losses}</span></td>
              <td class="rate">
                {#if row.percent !== null}
                  <span class="bar" aria-hidden="true"><span style="width: {row.percent}%"></span></span>
                  <span class="percent">{Math.round(row.percent)}%</span>
                {:else}<span class="muted">–</span>{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/each}
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(380px, 1fr));
    gap: var(--space-3);
    align-items: start;
  }
  section {
    padding: var(--space-2) var(--space-3) var(--space-3);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  td {
    padding: 3px 0;
  }
  .label {
    max-width: 160px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .record {
    padding: 3px var(--space-3);
    text-align: right;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .rate {
    width: 45%;
    white-space: nowrap;
  }
  .bar {
    display: inline-block;
    width: calc(100% - 4em);
    height: 8px;
    vertical-align: middle;
    background: var(--loss);
    opacity: 0.85;
    border-radius: 2px;
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--win);
  }
  .percent {
    display: inline-block;
    width: 3.5em;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .few {
    opacity: 0.55;
  }
</style>
