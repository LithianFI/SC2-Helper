<script lang="ts">
  import { onMount } from "svelte";
  import { focusGoal, setFocusGoal, type FocusGoal, type GameRow } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { endedAt } from "./format";
  import { METRICS, TREND_METRICS, average, benchmark, compare, difference, type MetricKey } from "./trends";

  /** One figure to work on over the next games. `played`: played games, newest first, all
   * matchups, over the chosen game time; `proRows` likewise. */
  let { played, proRows }: { played: GameRow[]; proRows: GameRow[] } = $props();

  const GAME_COUNTS = [10, 20, 30];
  const DEFAULT_GAMES = 20;
  const DEFAULT_METRIC: MetricKey = "supplyBlocked";

  let goal = $state<FocusGoal | null>(null);
  let isLoaded = $state(false);
  let error = $state<Failure | null>(null);
  let pickedMetric = $state<MetricKey>(DEFAULT_METRIC);
  let pickedGames = $state(DEFAULT_GAMES);

  const metric = $derived(goal ? (METRICS[goal.metric as MetricKey] ?? null) : null);
  /** Oldest first: the goal's games so far, up to its count. */
  const since = $derived(
    goal ? played.filter((game) => game.endedAtUnix > goal!.sinceUnix).reverse().slice(0, goal.games) : [],
  );
  /** As many games before the goal, to compare with. */
  const before = $derived(goal ? played.filter((game) => game.endedAtUnix <= goal!.sinceUnix).slice(0, goal.games) : []);
  const sinceAverage = $derived(metric ? average(since.map(metric.value)) : null);
  const beforeAverage = $derived(metric ? average(before.map(metric.value)) : null);
  const pro = $derived(
    metric ? benchmark(metric, proRows, new Set([...since, ...before].map((game) => game.matchup ?? ""))) : null,
  );
  const isDone = $derived(goal !== null && since.length >= goal.games);

  onMount(() => {
    focusGoal().then(
      (saved) => {
        goal = saved;
        isLoaded = true;
      },
      (failure) => (error = describeFailure("Could not load the focus goal.", failure)),
    );
  });

  async function save(next: FocusGoal | null) {
    try {
      await setFocusGoal(next);
      goal = next;
      error = null;
    } catch (failure) {
      error = describeFailure("Could not save the focus goal.", failure);
    }
  }

  const start = () => save({ metric: pickedMetric, sinceUnix: Math.floor(Date.now() / 1000), games: pickedGames });
</script>

<section class="panel focus">
  <h3 class="heading">Focus goal</h3>
  {#if error}<ErrorNote failure={error} />{/if}
  {#if !isLoaded}
    <p class="muted">Loading…</p>
  {:else if goal === null || metric === null}
    <p class="muted">Pick one figure to work on; your next games are compared with the same number of games before.</p>
    <div class="pick">
      <select bind:value={pickedMetric} aria-label="Figure">
        {#each TREND_METRICS as option (option.key)}<option value={option.key}>{option.label}</option>{/each}
      </select>
      <label>
        over the next
        <select bind:value={pickedGames}>
          {#each GAME_COUNTS as count (count)}<option value={count}>{count}</option>{/each}
        </select>
        games
      </label>
      <button class="primary" onclick={start}>Start</button>
    </div>
  {:else}
    <div class="status">
      <strong>{metric.label}</strong>
      <span class="muted">
        since {endedAt(goal.sinceUnix)} · {since.length} of {goal.games} games{isDone ? " · done" : ""}
        · {metric.isHigherBetter ? "higher is better" : "lower is better"}
      </span>
      <button class="end" onclick={() => save(null)}>{isDone ? "Pick a new goal" : "End goal"}</button>
    </div>
    <div class="figures">
      <div>
        <span class="label">Since the goal</span>
        <strong>{sinceAverage === null ? "–" : metric.format(sinceAverage)}</strong>
        {#if sinceAverage !== null && beforeAverage !== null}
          <span class="small {compare(metric, sinceAverage, beforeAverage)}">
            {difference(metric, sinceAverage, beforeAverage)} vs before
          </span>
        {/if}
      </div>
      <div>
        <span class="label">The {before.length} games before</span>
        <strong>{beforeAverage === null ? "–" : metric.format(beforeAverage)}</strong>
      </div>
      {#if !metric.isRating}
        <div>
          <span class="label">Pros</span>
          <strong class="benchmark">{pro === null ? "–" : metric.format(pro.median)}</strong>
        </div>
      {/if}
    </div>
    {#if since.length > 0}
      <div class="games" aria-label="Each game since the goal, oldest first">
        {#each since as game (game.id)}
          {@const value = metric.value(game)}
          <span
            class="game {value !== null && beforeAverage !== null ? compare(metric, value, beforeAverage) : ''}"
            title="{endedAt(game.endedAtUnix)} · {game.map}"
            >{value === null ? "–" : metric.format(value)}</span
          >
        {/each}
      </div>
    {:else}
      <p class="muted small">No games since the goal yet.</p>
    {/if}
  {/if}
</section>

<style>
  .focus {
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
  }
  .focus .heading {
    margin: 0 0 var(--space-2);
  }
  p {
    margin: 0 0 var(--space-2);
  }
  .pick,
  .status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-3);
  }
  .pick label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .end {
    margin-left: auto;
  }
  .figures {
    display: flex;
    gap: var(--space-6);
    margin: var(--space-3) 0;
  }
  .figures div {
    display: flex;
    flex-direction: column;
  }
  .label {
    color: var(--muted);
  }
  .figures strong {
    font-size: 18px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .benchmark {
    color: var(--benchmark);
  }
  .games {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
  .game {
    min-width: 2.5em;
    padding: 1px 6px;
    text-align: center;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .game.better {
    color: var(--win);
    border-color: var(--win);
  }
  .game.worse {
    color: var(--loss);
    border-color: var(--loss);
  }
  .small {
    font-size: 12px;
  }
  .better {
    color: var(--win);
  }
  .worse {
    color: var(--loss);
  }
</style>
