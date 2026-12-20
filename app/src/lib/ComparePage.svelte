<script lang="ts">
  import { onMount } from "svelte";
  import { compareBuilds, gameDetail, type BuildDiff, type GameDetail, type GamePhases, type GameRef, type GameTime, type MatchupTargets } from "./api";
  import GameTimePicker from "./GameTimePicker.svelte";
  import BuildTable from "./BuildTable.svelte";
  import BuildDiffSummary from "./BuildDiffSummary.svelte";
  import BuildDiffTable from "./BuildDiffTable.svelte";
  import TagChips from "./TagChips.svelte";
  import TimeChart from "./TimeChart.svelte";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { endedAt, gameTime } from "./format";
  import { CHART } from "./theme";
  import { WHOLE_GAME, minuteSpan, toRow } from "./timeRange";
  import { TREND_METRICS, compare, type TrendMetric } from "./trends";
  import { hideTimeCursor } from "./timeCursor";

  // Its charts show two games, not the game page's moment.
  hideTimeCursor();

  /** Two games side by side, each from a chosen player's view (`playerId` null: the page's default). */
  interface Side {
    game: GameRef;
    playerId: number | null;
  }

  let {
    sides,
    onBack,
    backLabel,
    timeFilter = null,
    workerTargets = [],
  }: {
    sides: [Side, Side];
    onBack: () => void;
    backLabel: string;
    timeFilter?: { time: GameTime; phases: GamePhases; onChange: (time: GameTime) => void } | null;
    workerTargets?: MatchupTargets[];
  } = $props();

  const CHART_HEIGHT = 160;
  const SIDE_NAMES = ["A", "B"];

  let details = $state<(GameDetail | null)[]>([null, null]);
  let loadError = $state<Failure | null>(null);
  let diff = $state<BuildDiff | null>(null);
  let diffError = $state<Failure | null>(null);
  /** Answers to older requests (the shown player changed since) are dropped. */
  let diffRequest = 0;
  let buildView = $state<"lined" | "sideBySide">("lined");

  /** One chart at a time, so the page needs no scrolling to reach them. */
  const CHARTS: { tab: string; title: string; pick: (detail: GameDetail) => number[] }[] = [
    { tab: "Workers", title: "Workers", pick: (detail) => detail.series.workers },
    { tab: "Supply used", title: "Supply used", pick: (detail) => detail.series.supplyUsed },
    {
      tab: "Bank",
      title: "Bank (minerals + gas)",
      pick: (detail) => detail.series.minerals.map((minerals, index) => minerals + detail.series.vespene[index]),
    },
  ];
  let chartIndex = $state(0);

  const span = $derived(timeFilter === null ? WHOLE_GAME : minuteSpan(timeFilter.time, timeFilter.phases));
  const colors = $derived([CHART.accent, CHART.compareSecond]);
  const loaded = $derived(details[0] !== null && details[1] !== null ? [details[0], details[1]] : null);
  const rows = $derived(
    loaded?.map((detail) => toRow(detail.record, span, targetsOf(detail.matchup))) ?? null,
  );
  // A rating isn't something one game does better than another.
  const figures = $derived(
    rows === null
      ? []
      : TREND_METRICS.filter((metric) => !metric.isRating)
          .map((metric) => ({ metric, values: rows.map(metric.value) }))
          .filter(({ values }) => values.some((value) => value !== null)),
  );
  // Both games on the longer one's clock; stats snapshots fall on the same times in every game.
  const seconds = $derived(
    loaded === null ? [] : longest(loaded.map((detail) => detail.series.seconds)),
  );

  function targetsOf(matchup: string) {
    return workerTargets.find((entry) => entry.matchup === matchup)?.targets ?? [];
  }

  function longest(series: number[][]): number[] {
    return series.reduce((best, next) => (next.length > best.length ? next : best), []);
  }

  /** The values on the shared clock, with gaps after the shorter game ended. */
  function padded(values: number[]): (number | null)[] {
    return seconds.map((_, index) => values[index] ?? null);
  }

  function load(index: number, playerId: number | null) {
    gameDetail(sides[index].game, playerId).then(
      (detail) => (details[index] = detail),
      (error) => (loadError = describeFailure("Could not load a game to compare.", error)),
    );
  }

  /** Side B from a player of A's race when no player was asked for: a pro game or a file
   * otherwise opens from whoever won or played first. */
  function sameRaceView(first: GameDetail, second: GameDetail): Promise<GameDetail> {
    if (sides[1].playerId !== null || second.race === first.race) return Promise.resolve(second);
    const match = second.players.find((player) => player.race === first.race);
    return match === undefined ? Promise.resolve(second) : gameDetail(sides[1].game, match.playerId);
  }

  async function loadBoth() {
    try {
      const [first, second] = await Promise.all(sides.map((side) => gameDetail(side.game, side.playerId)));
      details = [first, await sameRaceView(first, second)];
    } catch (error) {
      loadError = describeFailure("Could not load a game to compare.", error);
    }
  }

  // Again whenever either side shows another player.
  $effect(() => {
    if (loaded === null) return;
    const [first, second] = loaded;
    const request = ++diffRequest;
    diff = null;
    diffError = null;
    compareBuilds(sides[0].game, first.playerId, sides[1].game, second.playerId).then(
      (result) => {
        if (request === diffRequest) diff = result;
      },
      (error) => {
        if (request === diffRequest) diffError = describeFailure("Could not compare the builds.", error);
      },
    );
  });

  /** Which side's value is the better one; null when they're even or either is missing. */
  function betterSide(metric: TrendMetric, values: (number | null)[]): number | null {
    const [first, second] = values;
    if (first === null || second === null) return null;
    const result = compare(metric, first, second);
    return result === "same" ? null : result === "better" ? 0 : 1;
  }

  onMount(loadBoth);
</script>

<main>
  <div class="top">
    <button onclick={onBack}>← {backLabel}</button>
    <h2>Compare games</h2>
    {#if timeFilter !== null}
      <GameTimePicker time={timeFilter.time} phases={timeFilter.phases} onChange={timeFilter.onChange} />
    {/if}
  </div>

  {#if loadError}
    <ErrorNote failure={loadError} />
  {:else if loaded === null || rows === null}
    <p class="muted">Loading…</p>
  {:else}
    <div class="heads">
      {#each loaded as detail, index (index)}
        <section class="panel head" style:border-top-color={colors[index]}>
          <div class="title">
            <strong style:color={colors[index]}>{SIDE_NAMES[index]}</strong>
            <strong>{detail.map} · {detail.matchup}</strong>
            <span class={detail.result.toLowerCase()}>{detail.result}</span>
          </div>
          <div class="muted">
            {endedAt(detail.endedAtUnix)} · {gameTime(detail.durationSeconds)}
            {#if "file" in sides[index].game}· opened from a file{/if}
          </div>
          <label class="shown-player">
            <span class="muted">Showing</span>
            <select value={detail.playerId} onchange={(event) => load(index, Number(event.currentTarget.value))}>
              {#each detail.players as player (player.playerId)}
                <option value={player.playerId}>{player.name} ({player.race})</option>
              {/each}
            </select>
            <span class="muted">vs {detail.opponents.join(", ") || "nobody"}</span>
          </label>
          {#each [{ label: "Opening", isOwn: true }, { label: "Opponent", isOwn: false }] as part (part.isOwn)}
            {@const tags = detail.tags.filter((tag) => tag.isOwn === part.isOwn)}
            {#if tags.length > 0}<div><span class="muted">{part.label}:</span> <TagChips {tags} showTimes /></div>{/if}
          {/each}
        </section>
      {/each}
    </div>

    <div class="layout">
      <div class="charts">
        {#if diffError}
          <ErrorNote failure={diffError} />
        {:else if diff !== null}
          <BuildDiffSummary {diff} {colors} races={loaded.map((detail) => detail.race)} />
        {/if}
        <section class="panel figures" aria-label="Figures of both games">
          <table class="data-table">
            <thead>
              <tr>
                <th>Figure</th>
                {#each SIDE_NAMES as name, index (name)}<th class="num" style:color={colors[index]}>{name}</th>{/each}
              </tr>
            </thead>
            <tbody>
              {#each figures as { metric, values } (metric.key)}
                {@const better = betterSide(metric, values)}
                <tr>
                  <td>{metric.label} <span class="muted hint">{metric.isHigherBetter ? "↑" : "↓"}</span></td>
                  {#each values as value, index (index)}
                    <td class="num" class:better={better === index}>{value === null ? "–" : metric.format(value)}</td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </section>
        <div class="tab-strip" role="tablist" aria-label="Chart">
          {#each CHARTS as { tab }, index (tab)}
            <button
              role="tab"
              class:active={chartIndex === index}
              aria-selected={chartIndex === index}
              onclick={() => (chartIndex = index)}>{tab}</button
            >
          {/each}
        </div>
        {@render chart(CHARTS[chartIndex].title, CHARTS[chartIndex].pick)}
      </div>

      <div class="builds">
        <div class="tab-strip" role="tablist">
          <button
            role="tab"
            class:active={buildView === "lined"}
            aria-selected={buildView === "lined"}
            onclick={() => (buildView = "lined")}>Lined up</button
          >
          <button
            role="tab"
            class:active={buildView === "sideBySide"}
            aria-selected={buildView === "sideBySide"}
            onclick={() => (buildView = "sideBySide")}>Side by side</button
          >
        </div>
        <!-- One scroll for both builds, so they stay side by side. -->
        <div class="builds-scroll">
          {#if buildView === "lined"}
            <section class="build panel" aria-label="Both builds lined up">
              {#if diff !== null}
                <BuildDiffTable rows={diff.rows} {colors} />
              {:else if diffError === null}
                <p class="muted">Loading…</p>
              {/if}
            </section>
          {:else}
            <div class="side-by-side">
              {#each loaded as detail, index (index)}
                <section class="build panel" aria-label="Build order of {SIDE_NAMES[index]}">
                  <h3 class="heading" title={detail.playerName} style:color={colors[index]}>
                    {SIDE_NAMES[index]} · {detail.playerName}
                  </h3>
                  <BuildTable steps={detail.build} />
                </section>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    </div>
  {/if}
</main>

{#snippet chart(title: string, pick: (detail: GameDetail) => number[])}
  {#if loaded !== null}
    <!-- Charts draw once, so a new view or another chart means a new chart. -->
    {#key loaded}
      {#key chartIndex}
        <TimeChart
          {title}
          height={CHART_HEIGHT}
          {seconds}
          lines={loaded.map((detail, index) => ({
            label: `${SIDE_NAMES[index]} ${detail.playerName}`,
            values: padded(pick(detail)),
            color: colors[index],
          }))}
        />
      {/key}
    {/key}
  {/if}
{/snippet}

<style>
  main {
    padding: var(--space-3) var(--space-4);
  }
  .top {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    margin-bottom: var(--space-3);
  }
  h2 {
    margin: 0;
    font-size: 18px;
  }
  .heads {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--space-3);
    margin-bottom: var(--space-3);
  }
  .head {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-3) var(--space-4);
    border-top: 3px solid;
  }
  .title {
    display: flex;
    gap: var(--space-2);
    align-items: baseline;
  }
  .shown-player {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .shown-player select {
    padding-top: 0;
    padding-bottom: 0;
  }
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: var(--space-4);
    align-items: start;
  }
  .charts {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .figures {
    padding: var(--space-2) var(--space-3);
  }
  .hint {
    font-size: 12px;
  }
  .better {
    color: var(--win);
  }
  /* Stays in view while the charts scroll past. */
  .builds {
    position: sticky;
    top: calc(var(--header-height) + var(--space-3));
    max-height: calc(100vh - var(--header-height) - 2 * var(--space-3));
    width: calc(2 * var(--build-column) + var(--space-3));
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    --build-column: 250px;
  }
  .builds-scroll {
    overflow-y: auto;
    min-height: 0;
  }
  .side-by-side {
    display: grid;
    grid-template-columns: repeat(2, var(--build-column));
    gap: var(--space-3);
    align-items: start;
  }
  .build {
    padding: 0 var(--space-3) var(--space-2);
  }
  /* Names stay in view while the builds scroll. */
  .build .heading {
    position: sticky;
    top: 0;
    z-index: 1;
    margin: 0;
    padding: var(--space-2) 0;
    background: var(--panel-solid);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
