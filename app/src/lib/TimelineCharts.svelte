<script lang="ts">
  import type { GameDetail, WorkerTarget } from "./api";
  import TimeChart from "./TimeChart.svelte";
  import Timeline from "./Timeline.svelte";
  import { CHART } from "./theme";
  import { targetLine } from "./workerTargets";

  /** The game's time charts stacked on one time axis, beside the minimap: each marks the page's
   * moment and reads out its values there; a click or drag on any moves it. */
  let {
    detail,
    ownLabel,
    enemyLabel,
    targets,
  }: { detail: GameDetail; ownLabel: string; enemyLabel: string; targets: WorkerTarget[] } = $props();

  const PERCENT = 100;
  const EVEN = 50;
  const HEIGHT = 84;
  /** The last chart also carries the time axis's labels. */
  const AXIS_HEIGHT = 26;

  const duration = $derived(detail.durationSeconds);
  const series = $derived(detail.series);
  const lanes = $derived([
    { label: "Supply blocked", ranges: detail.supplyBlocks, color: CHART.supplyBlock },
    ...(detail.race === "Protoss" || detail.race === "Terran"
      ? [
          { label: "Worker gaps", ranges: detail.probeGaps, color: CHART.probeGap },
          { label: "Production idle", ranges: detail.productionIdle, color: CHART.productionIdle },
        ]
      : []),
  ]);
  const fightRanges = $derived(
    detail.army.fights.map((fight) => ({ startSeconds: fight.startSeconds, endSeconds: fight.endSeconds })),
  );
</script>

<section class="panel stack" aria-label="Time charts">
  <Timeline durationSeconds={duration} {lanes} compact />
  {#if detail.winChance}
    {@const winChance = detail.winChance}
    <TimeChart
      compact
      showTimeAxis={false}
      xMax={duration}
      title="Chance to win"
      height={HEIGHT}
      seconds={winChance.seconds}
      lines={[
        { label: detail.playerName, values: winChance.chance.map((chance) => chance * PERCENT), color: CHART.accent },
        { label: "Even", values: winChance.seconds.map(() => EVEN), color: CHART.muted, isDashed: true, isGuide: true },
      ]}
      bands={{
        ranges: winChance.swings.map((swing) => ({ startSeconds: swing.fromSeconds, endSeconds: swing.toSeconds })),
        color: CHART.fightBand,
      }}
      yRange={[0, PERCENT]}
      yUnit="%"
    />
  {/if}
  <TimeChart
    compact
    showTimeAxis={false}
    xMax={duration}
    title="Army value"
    height={HEIGHT}
    seconds={detail.army.seconds}
    lines={[
      { label: ownLabel, values: detail.army.ownValue, color: CHART.accent },
      { label: enemyLabel, values: detail.army.enemyValue, color: CHART.enemy },
    ]}
    bands={{ ranges: fightRanges, color: CHART.fightBand }}
  />
  <TimeChart
    compact
    showTimeAxis={false}
    xMax={duration}
    title="Workers"
    height={HEIGHT}
    seconds={series.seconds}
    lines={[
      { label: "Workers", values: series.workers, color: CHART.accent },
      ...(targets.length > 0
        ? [{ label: "Target", values: targetLine(series.seconds, targets), color: CHART.muted, isDashed: true }]
        : []),
    ]}
    bands={{ ranges: detail.probeGaps, color: CHART.probeGapBand }}
  />
  <TimeChart
    compact
    showTimeAxis={false}
    xMax={duration}
    title="Supply"
    height={HEIGHT}
    seconds={series.seconds}
    lines={[
      { label: "Used", values: series.supplyUsed, color: CHART.accent },
      { label: "Cap", values: series.supplyCap, color: CHART.muted, isDashed: true },
    ]}
    bands={{ ranges: detail.supplyBlocks, color: CHART.supplyBlockBand }}
  />
  <TimeChart
    compact
    xMax={duration}
    title="Bank (unspent)"
    height={HEIGHT + AXIS_HEIGHT}
    seconds={series.seconds}
    lines={[
      { label: "Minerals", values: series.minerals, color: CHART.minerals },
      { label: "Vespene", values: series.vespene, color: CHART.vespene },
    ]}
    bands={{ ranges: detail.productionIdle, color: CHART.productionIdleBand }}
  />
</section>

<style>
  .stack {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
  }
</style>
