<script lang="ts">
  import { onMount } from "svelte";
  import uPlot from "uplot";
  import "uplot/dist/uPlot.min.css";
  import { CHART } from "./theme";
  import type { Benchmark } from "./trends";

  /** One point per game, oldest first; `labels` name each game for the legend.
   *  `benchmark`, when known, is drawn as the pros' median (dashed) over their middle half (band). */
  let {
    title,
    hint,
    labels,
    values,
    smoothed,
    format,
    benchmark = null,
  }: {
    title: string;
    hint: string;
    labels: string[];
    values: (number | null)[];
    smoothed: (number | null)[];
    format: (value: number) => string;
    benchmark?: Benchmark | null;
  } = $props();

  const HEIGHT = 170;
  const POINT_SIZE = 5;
  const DASH = [6, 4];
  // Positions in the data and series lists below.
  const HIGH_SERIES = 4;
  const LOW_SERIES = 5;

  let container: HTMLDivElement;
  /** The game under the cursor, as an index into `values`; null when the cursor is away. */
  let hovered = $state<number | null>(null);

  function axis(): uPlot.Axis {
    return { stroke: CHART.axis, grid: { stroke: CHART.grid }, ticks: { stroke: CHART.grid } };
  }

  const shown = (value: number | null | undefined) => (value === null || value === undefined ? "–" : format(value));

  function options(width: number): uPlot.Options {
    return {
      width,
      height: HEIGHT,
      cursor: { drag: { x: false, y: false } },
      // A fixed one-line readout below replaces the legend, which wraps and resizes the panel.
      legend: { show: false },
      hooks: {
        setCursor: [
          (plot) => {
            const index = plot.cursor.idx;
            hovered = index === null || index === undefined ? null : index;
          },
        ],
      },
      scales: { x: { time: false } },
      axes: [
        // Game numbers mean little; the legend names the game under the cursor instead.
        { ...axis(), values: (_plot, ticks) => ticks.map(() => "") },
        { ...axis(), values: (_plot, ticks) => ticks.map(shown), size: 56 },
      ],
      series: [
        {},
        {
          stroke: CHART.muted,
          width: 0,
          points: { show: true, size: POINT_SIZE, stroke: CHART.muted, fill: CHART.muted },
        },
        { stroke: CHART.accent, width: 2, spanGaps: true, points: { show: false } },
        { stroke: CHART.benchmark, width: 1.5, dash: DASH, points: { show: false } },
        // Edges of the pro band: only the fill between them is drawn.
        { stroke: "transparent", width: 0, points: { show: false } },
        { stroke: "transparent", width: 0, points: { show: false } },
      ],
      bands: [{ series: [HIGH_SERIES, LOW_SERIES], fill: CHART.benchmarkBand }],
    };
  }

  onMount(() => {
    const indexes = values.map((_, index) => index + 1);
    const level = (pick: (pro: Benchmark) => number) => values.map(() => (benchmark ? pick(benchmark) : null));
    const data = [
      indexes,
      values,
      smoothed,
      level((pro) => pro.median),
      level((pro) => pro.high),
      level((pro) => pro.low),
    ] as uPlot.AlignedData;
    const plot = new uPlot(options(container.clientWidth), data, container);
    const observer = new ResizeObserver(() => plot.setSize({ width: container.clientWidth, height: HEIGHT }));
    observer.observe(container);
    return () => {
      observer.disconnect();
      plot.destroy();
    };
  });
</script>

<section class="panel">
  <h3 class="heading">{title} <span class="hint">{hint}</span></h3>
  <div bind:this={container}></div>
  <p class="readout">
    {#if hovered === null}
      <span class="muted">Hover a point for the game ·</span>
      <span class="dot"></span> game <span class="line"></span> 5-game average
      {#if benchmark !== null}
        <span title="Dashed: the pros' median. Shaded: their middle half.">
          <span class="line pro"></span> pros
        </span>
      {/if}
    {:else}
      {labels[hovered]} — <strong>{shown(values[hovered])}</strong>, 5-game avg {shown(smoothed[hovered])}{#if benchmark !== null}{", pros "}{shown(benchmark.median)}{/if}
    {/if}
  </p>
</section>

<style>
  section {
    padding: 8px 12px;
    min-width: 0;
  }
  .readout {
    margin: 4px 0 0;
    height: 1.4em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 13px;
  }
  .muted {
    color: var(--muted);
  }
  .dot,
  .line {
    display: inline-block;
    vertical-align: middle;
    margin: 0 2px 0 6px;
  }
  .dot {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--muted);
  }
  .line {
    width: 14px;
    height: 2px;
    background: var(--accent);
  }
  .line.pro {
    background: repeating-linear-gradient(90deg, var(--benchmark) 0 4px, transparent 4px 7px);
  }
  .hint {
    text-transform: none;
    letter-spacing: normal;
    font-weight: 400;
    margin-left: 6px;
  }
</style>
