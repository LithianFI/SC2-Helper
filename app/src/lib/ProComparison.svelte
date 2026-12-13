<script lang="ts">
  import type { GameRow } from "./api";
  import {
    MIN_BENCHMARK_GAMES,
    SPENDING_QUOTIENT_LABEL,
    TREND_METRICS,
    benchmark,
    compare,
    difference,
    proRange,
  } from "./trends";

  /** One of the owner's games, against pro games in the same matchup. */
  let { row, proRows }: { row: GameRow; proRows: GameRow[] } = $props();

  const PERCENT = 100;

  const matchups = $derived(new Set(row.matchup === null ? [] : [row.matchup]));
  const lines = $derived(
    TREND_METRICS.map((metric) => ({ metric, value: metric.value(row), pro: benchmark(metric, proRows, matchups) }))
      .filter((line) => line.value !== null),
  );
  const hasBenchmarks = $derived(lines.some((line) => line.pro !== null));
</script>

<section class="panel">
  <h3 class="heading">Compared with pros <span class="hint">{row.matchup}</span></h3>
  {#if proRows.length === 0}
    <p class="muted">Add pro replay folders in the Pro tab to compare.</p>
  {:else if !hasBenchmarks}
    <p class="muted">Fewer than {MIN_BENCHMARK_GAMES} pro games in {row.matchup}.</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th></th>
          <th class="num">This game</th>
          <th class="num" title="Pros' median">Pros</th>
          <th class="num" title="The middle half of pro games">Pro range</th>
          <th class="num"></th>
        </tr>
      </thead>
      <tbody>
        {#each lines as { metric, value, pro } (metric.label)}
          <!-- Always true after the filter; narrows the type. -->
          {#if value !== null}
            <tr>
              <td>{metric.label}</td>
              <td class="num">{metric.format(value)}</td>
              {#if pro === null}
                <td class="num muted">–</td><td></td><td></td>
              {:else}
                <td class="num pro">{metric.format(pro.median)}</td>
                <td class="num range">{proRange(metric, pro)}</td>
                <td class="num {compare(metric, value, pro.median)}">
                  {metric.label === SPENDING_QUOTIENT_LABEL
                    ? `${Math.round((value / pro.median) * PERCENT)}% of pros`
                    : difference(metric, value, pro.median)}
                </td>
              {/if}
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<style>
  section {
    padding: 8px 12px;
  }
  .hint {
    text-transform: none;
    letter-spacing: normal;
    font-weight: 400;
    margin-left: 6px;
  }
  table {
    border-collapse: collapse;
  }
  th {
    font-size: 11px;
    font-weight: 600;
    color: var(--muted);
    text-align: right;
    padding: 0 0 4px 24px;
  }
  td {
    padding: 2px 0 2px 24px;
  }
  td:first-child {
    padding-left: 0;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .pro {
    color: var(--benchmark);
  }
  .range {
    color: var(--muted);
  }
  .better {
    color: var(--win);
  }
  .worse {
    color: var(--loss);
  }
  .muted {
    color: var(--muted);
  }
</style>
