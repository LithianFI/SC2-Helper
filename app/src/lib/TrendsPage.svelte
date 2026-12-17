<script lang="ts">
  import type { GameFilters, GameRow, GameTime } from "./api";
  import GameTimePicker from "./GameTimePicker.svelte";
  import SettingsFilterNote from "./SettingsFilterNote.svelte";
  import { endedAt } from "./format";
  import TrendChart from "./TrendChart.svelte";
  import FocusGoal from "./FocusGoal.svelte";
  import WinRates from "./WinRates.svelte";
  import { breakdowns } from "./winRates";
  import {
    TREND_METRICS,
    average,
    benchmark,
    compare,
    difference,
    proDelta,
    proRange,
    rollingAverage,
    type TrendMetric,
  } from "./trends";

  /** All games, newest first, as the Games tab has them; `proRows` are pro games, one per player. */
  /** `filters`: the settings that chose `games`; `onEditFilters` opens them. */
  let {
    games,
    proRows,
    filters,
    onEditFilters,
    onGameTimeChange,
  }: {
    games: GameRow[];
    proRows: GameRow[];
    filters: GameFilters;
    onEditFilters: () => void;
    onGameTimeChange: (time: GameTime) => void;
  } = $props();

  const ALL = "all";
  const RANGES = [
    { label: "Last 20", count: 20 },
    { label: "Last 50", count: 50 },
    { label: "All", count: Infinity },
  ];
  const SMOOTHING_GAMES = 5;
  const PERCENT = 100;

  type View = "overview" | "winRates" | "charts";
  const VIEWS: { view: View; label: string }[] = [
    { view: "overview", label: "Overview" },
    { view: "winRates", label: "Win rates" },
    { view: "charts", label: "Charts" },
  ];

  let matchup = $state(ALL);
  let rangeCount = $state(RANGES[0].count);
  let view = $state<View>("overview");

  const played = $derived(games.filter((game) => game.kind === "played"));
  const matchups = $derived([...new Set(played.map((game) => game.matchup ?? ""))].filter(Boolean).sort());
  // Oldest first, so the charts read left to right.
  const selected = $derived(
    played
      .filter((game) => matchup === ALL || game.matchup === matchup)
      .slice(0, rangeCount)
      .reverse(),
  );
  const wins = $derived(selected.filter((game) => game.result === "Win").length);
  const chartInputs = $derived([selected, proRows]);
  // Pros in the same matchups as the games shown.
  const proMatchups = $derived(
    new Set(matchup === ALL ? selected.map((game) => game.matchup ?? "") : [matchup]),
  );
  const winRates = $derived(breakdowns(selected, played, matchup === ALL));
  const labels = $derived(selected.map((game) => `${endedAt(game.endedAtUnix)} · ${game.map}`));
  const series = $derived(
    TREND_METRICS.map((metric) => {
      const values = selected.map(metric.value);
      return {
        metric,
        values,
        smoothed: rollingAverage(values, SMOOTHING_GAMES),
        mean: average(values),
        pro: benchmark(metric, proRows, proMatchups),
      };
    })
      // Race-specific metrics (chrono, inject) have nothing to show for other races.
      .filter(({ values, pro }) => pro !== null || values.some((value) => value !== null)),
  );
</script>

<main>
  <div class="filters">
    <label>
      Matchup
      <select bind:value={matchup}>
        <option value={ALL}>All</option>
        {#each matchups as option (option)}<option value={option}>{option}</option>{/each}
      </select>
    </label>
    <label>
      Games
      <select bind:value={rangeCount}>
        {#each RANGES as range (range.label)}<option value={range.count}>{range.label}</option>{/each}
      </select>
    </label>
    <GameTimePicker time={filters.gameTime} phases={filters.gamePhases} onChange={onGameTimeChange} />
    <SettingsFilterNote {filters} onEdit={onEditFilters} />
  </div>

  <div class="tab-strip views" role="tablist">
    {#each VIEWS as option (option.view)}
      <button
        role="tab"
        id="stats-{option.view}-tab"
        aria-controls="stats-{option.view}"
        aria-selected={view === option.view}
        class:active={view === option.view}
        onclick={() => (view = option.view)}>{option.label}</button
      >
    {/each}
  </div>

  {#if view === "overview"}
    <div role="tabpanel" id="stats-overview" aria-labelledby="stats-overview-tab">
      <!-- All matchups, whatever the filters: a goal follows every game. -->
      <FocusGoal {played} {proRows} />
      {@render summary()}
    </div>
  {:else if selected.length === 0}
    <p class="muted">No played games for this selection.</p>
  {:else if view === "winRates"}
    <div role="tabpanel" id="stats-winRates" aria-labelledby="stats-winRates-tab">
      <WinRates breakdowns={winRates} />
    </div>
  {:else}
    <div role="tabpanel" id="stats-charts" aria-labelledby="stats-charts-tab">
      {@render charts()}
    </div>
  {/if}
</main>

{#snippet summary()}
  {#if selected.length === 0}
    <p class="muted">No played games for this selection.</p>
  {:else}
    <section class="summary panel">
      <div>
        <span class="heading">Games</span>
        <strong>{selected.length}</strong>
      </div>
      <div>
        <span class="heading">Win rate</span>
        <strong>{Math.round((wins / selected.length) * PERCENT)}%</strong>
      </div>
      {#each series as { metric, values, mean, pro } (metric.label)}
        <div>
          <span class="heading">{metric.label}</span>
          {#if metric.isRating}
            {@render rating(metric, values)}
          {:else}
            <strong>{mean === null ? "–" : metric.format(mean)}</strong>
            {#if pro === null}
              <span class="pro missing">too few pro games</span>
            {:else}
              <span class="pro" title="Pros' median; their middle half is {proRange(metric, pro)}">
                pros {metric.format(pro.median)}
                {#if mean !== null}
                  <span class={compare(metric, mean, pro.median)}>
                    {proDelta(metric, mean, pro.median)}
                  </span>
                {/if}
              </span>
            {/if}
          {/if}
        </div>
      {/each}
    </section>
  {/if}
{/snippet}

<!-- The latest rating, and how far it moved over the games shown. -->
{#snippet rating(metric: TrendMetric, values: (number | null)[])}
  {@const known = values.filter((value) => value !== null)}
  {@const latest = known.at(-1)}
  {@const first = known[0]}
  <strong>{latest === undefined ? "–" : metric.format(latest)}</strong>
  {#if latest !== undefined && known.length > 1}
    <span class="change" title="Change from the first of these games to the latest, going into each game">
      <span class={compare(metric, latest, first)}>{difference(metric, latest, first)}</span> over {known.length} games
    </span>
  {/if}
{/snippet}

{#snippet charts()}
  <!-- Charts draw once, so new games or pro data mean new charts. -->
  {#key chartInputs}
    <div class="charts">
      {#each series as { metric, values, smoothed, pro } (metric.label)}
        <TrendChart
          title={metric.label}
          hint={metric.isHigherBetter ? "higher is better" : "lower is better"}
          {labels}
          {values}
          {smoothed}
          format={metric.format}
          benchmark={pro}
        />
      {/each}
    </div>
  {/key}
{/snippet}

<style>
  main {
    padding: var(--space-3) var(--space-4);
  }
  .filters {
    display: flex;
    gap: var(--space-5);
    margin-bottom: var(--space-3);
  }
  .views {
    margin-bottom: var(--space-3);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3) var(--space-5);
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }
  .summary div {
    display: flex;
    flex-direction: column;
  }
  .summary .heading {
    margin: 0 0 2px;
  }
  .summary strong {
    font-size: 18px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .charts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(420px, 1fr));
    gap: var(--space-3);
  }
  .pro {
    font-size: 12px;
    color: var(--benchmark);
  }
  .same {
    color: var(--text);
  }
  .pro.missing {
    color: var(--muted);
  }
  .change {
    font-size: 12px;
    color: var(--muted);
  }
  .better {
    color: var(--win);
  }
  .worse {
    color: var(--loss);
  }
</style>
