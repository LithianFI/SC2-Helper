<script lang="ts">
  import { onMount } from "svelte";
  import uPlot from "uplot";
  import "uplot/dist/uPlot.min.css";
  import { CHART } from "./theme";

  /** One point per game, oldest first; `labels` name each game for the legend. */
  let {
    title,
    hint,
    labels,
    values,
    smoothed,
    format,
  }: {
    title: string;
    hint: string;
    labels: string[];
    values: (number | null)[];
    smoothed: (number | null)[];
    format: (value: number) => string;
  } = $props();

  const HEIGHT = 170;
  const POINT_SIZE = 5;

  let container: HTMLDivElement;

  function axis(): uPlot.Axis {
    return { stroke: CHART.axis, grid: { stroke: CHART.grid }, ticks: { stroke: CHART.grid } };
  }

  const shown = (value: number | null | undefined) => (value === null || value === undefined ? "–" : format(value));

  function options(width: number): uPlot.Options {
    return {
      width,
      height: HEIGHT,
      cursor: { drag: { x: false, y: false } },
      scales: { x: { time: false } },
      axes: [
        // Game numbers mean little; the legend names the game under the cursor instead.
        { ...axis(), values: (_plot, ticks) => ticks.map(() => "") },
        { ...axis(), values: (_plot, ticks) => ticks.map(shown), size: 56 },
      ],
      series: [
        { label: "Game", value: (_plot, index) => labels[(index ?? 1) - 1] ?? "–" },
        {
          label: "Game value",
          stroke: CHART.muted,
          width: 0,
          points: { show: true, size: POINT_SIZE, stroke: CHART.muted, fill: CHART.muted },
          value: (_plot, value) => shown(value),
        },
        {
          label: "Average of last 5",
          stroke: CHART.accent,
          width: 2,
          spanGaps: true,
          points: { show: false },
          value: (_plot, value) => shown(value),
        },
      ],
    };
  }

  onMount(() => {
    const indexes = values.map((_, index) => index + 1);
    const data = [indexes, values, smoothed] as uPlot.AlignedData;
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
</section>

<style>
  section {
    padding: 8px 12px;
    min-width: 0;
  }
  .hint {
    text-transform: none;
    letter-spacing: normal;
    font-weight: 400;
    margin-left: 6px;
  }
</style>
