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
  <span class="heading">{label}{#if info}<Info {label} text={info} />{/if}</span>
  <strong class:warn={comparison?.isFlagged}>
    {value}{#if comparison?.isFlagged}<span class="flag" aria-label="worse than most pros">⚠&#xFE0E;</span>{/if}
  </strong>
  {#if detail}<span class="muted small">{detail}</span>{/if}
  {#if comparison}
    <span class="small">
      <span class="pro">pros {comparison.median}</span>
      <span class="muted">({comparison.range})</span>
      <span class={comparison.verdict}>{comparison.delta}</span>
    </span>
  {/if}
</div>

<style>
  .tile {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .heading {
    margin: 0 0 2px;
    white-space: nowrap;
  }
  strong {
    font-size: 18px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .small {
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
