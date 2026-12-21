<script lang="ts">
  import type { GamePhases, GameRow, GameTime } from "./api";
  import GameTimePicker from "./GameTimePicker.svelte";
  import { isOneVsOne } from "./filters";
  import { MIN_BENCHMARK_GAMES, TREND_METRICS, benchmarkLookup, proRange } from "./trends";

  /** `proRows`: reference games, one per player, over the chosen game time. */
  let {
    proRows,
    time,
    phases,
    onTimeChange,
  }: {
    proRows: GameRow[];
    time: GameTime;
    phases: GamePhases;
    onTimeChange: (time: GameTime) => void;
  } = $props();

  /** 1v1 only: team and free-for-all games would add columns like "PPvTZ" and "Pv". */
  const matchups = $derived(
    [...new Set(proRows.map((row) => row.matchup).filter((matchup) => matchup !== null && isOneVsOne(matchup)))].sort(),
  );
  const gameCounts = $derived(
    new Map(matchups.map((matchup) => [matchup, proRows.filter((row) => row.matchup === matchup).length])),
  );
  const lookup = $derived(benchmarkLookup(proRows));
  /** Race-specific metrics (Chrono, inject…) only where some matchup has them. */
  const metrics = $derived(
    TREND_METRICS.filter((metric) => matchups.some((matchup) => lookup(metric, matchup) !== null)),
  );
</script>

<div class="intro">
  <p class="muted">
    Your games are compared with these: the median of the reference players' games, and the middle half of them
    below it. A matchup needs {MIN_BENCHMARK_GAMES} games for a value.
  </p>
  <GameTimePicker {time} {phases} onChange={onTimeChange} />
</div>

<div class="panel">
  <table class="data-table">
    <thead>
      <tr>
        <th>Metric</th>
        {#each matchups as matchup (matchup)}
          <th class="num">{matchup} <span class="muted games">{gameCounts.get(matchup)} games</span></th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each metrics as metric (metric.key)}
        <tr>
          <td>{metric.label}</td>
          {#each matchups as matchup (matchup)}
            {@const value = lookup(metric, matchup)}
            <td class="num">
              {#if value}
                {metric.format(value.median)}<span class="range muted">{proRange(metric, value)}</span>
              {:else}<span class="muted">–</span>{/if}
            </td>
          {/each}
        </tr>
      {:else}
        <tr>
          <td colspan={matchups.length + 1} class="empty">
            Not enough reference games for any benchmark yet: a matchup needs {MIN_BENCHMARK_GAMES}.
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .intro {
    display: flex;
    align-items: center;
    gap: var(--space-5);
    margin-bottom: var(--space-3);
  }
  .intro p {
    margin: 0;
    flex: 1;
  }
  th {
    position: sticky;
    top: var(--header-height);
    background: var(--panel-solid);
    padding: 10px;
    border-bottom: 1px solid var(--border-strong);
    vertical-align: bottom;
  }
  td {
    padding: 6px 10px;
    white-space: nowrap;
  }
  .games,
  .range {
    display: block;
    font-size: 12px;
    font-weight: normal;
  }
  .empty {
    text-align: center;
    color: var(--muted);
    padding: var(--space-6);
  }
</style>
