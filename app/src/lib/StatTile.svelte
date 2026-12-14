<script lang="ts">
  import Info from "./Info.svelte";
  import { compare, isWorseThanMostPros, proDelta, proRange, type Benchmark, type TrendMetric } from "./trends";

  /** One figure of a game. With `metric`, `metricValue` and `pro`, it is compared with pro games. */
  let {
    label,
    value,
    detail = null,
    info = null,
    metric = null,
    metricValue = null,
    pro = null,
  }: {
    label: string;
    value: string;
    detail?: string | null;
    info?: string | null;
    metric?: TrendMetric | null;
    metricValue?: number | null;
    pro?: Benchmark | null;
  } = $props();

  const comparison = $derived(
    metric !== null && metricValue !== null && pro !== null
      ? {
          median: metric.format(pro.median),
          range: proRange(metric, pro),
          delta: proDelta(metric, metricValue, pro.median),
          verdict: compare(metric, metricValue, pro.median),
          isFlagged: isWorseThanMostPros(metric, metricValue, pro),
        }
      : null,
  );
</script>

<div class="tile">
  <span class="label">{label}{#if info}<Info {label} text={info} />{/if}</span>
  <strong class:warn={comparison?.isFlagged}>
    {value}{#if comparison?.isFlagged}<span class="flag" aria-label="worse than most pros">⚠&#xFE0E;</span>{/if}
  </strong>
  {#if detail || comparison}
    <span class="sub">
      {#if detail}<span class="muted">{detail}</span>{/if}
      {#if comparison}
        <span class="nowrap">
          <span class="pro">pros {comparison.median}</span>
          <span class="muted">({comparison.range})</span>
          <span class={comparison.verdict}>{comparison.delta}</span>
        </span>
      {/if}
    </span>
  {/if}
</div>

<style>
  /* One row per figure: label and value on a line, the detail and pro comparison under them. */
  .tile {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: baseline;
    column-gap: var(--space-3);
    min-width: 0;
  }
  .label {
    color: var(--muted);
    /* No overflow clipping: it would cut off the ⓘ popover. */
    white-space: nowrap;
  }
  strong {
    font-size: 16px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .sub {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    column-gap: var(--space-2);
    font-size: 12px;
  }
  .pro {
    color: var(--benchmark);
  }
  .better {
    color: var(--win);
  }
  .worse {
    color: var(--loss);
  }
</style>
