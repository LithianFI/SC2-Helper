<script lang="ts" module>
  const DEFAULT_HEIGHT = 200;

  export interface ChartLine {
    label: string;
    /** Null leaves a gap. */
    values: (number | null)[];
    color: string;
    isDashed?: boolean;
  }

  export interface ChartBands {
    ranges: TimeRange[];
    color: string;
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import uPlot from "uplot";
  import "uplot/dist/uPlot.min.css";
  import type { TimeRange } from "./api";
  import { gameTime } from "./format";
  import { CHART } from "./theme";

  let {
    title,
    seconds,
    lines,
    bands = null,
    height = DEFAULT_HEIGHT,
  }: { title: string; seconds: number[]; lines: ChartLine[]; bands?: ChartBands | null; height?: number } = $props();

  const DASH = [6, 4];
  /** Time-axis tick steps in seconds, so ticks land on whole minutes. */
  const TIME_TICK_STEPS = [30, 60, 120, 300, 600];

  let container: HTMLDivElement;

  /** Shades time ranges (e.g. supply blocks) behind the lines. */
  function bandsPlugin(shaded: ChartBands): uPlot.Plugin {
    return {
      hooks: {
        drawClear: (plot) => {
          const { ctx, bbox } = plot;
          ctx.save();
          ctx.fillStyle = shaded.color;
          for (const range of shaded.ranges) {
            const left = plot.valToPos(range.startSeconds, "x", true);
            const right = plot.valToPos(range.endSeconds, "x", true);
            ctx.fillRect(left, bbox.top, Math.max(right - left, 1), bbox.height);
          }
          ctx.restore();
        },
      },
    };
  }

  function axis(): uPlot.Axis {
    return { stroke: CHART.axis, grid: { stroke: CHART.grid }, ticks: { stroke: CHART.grid } };
  }

  function options(width: number): uPlot.Options {
    return {
      width,
      height,
      cursor: { drag: { x: false, y: false } },
      scales: { x: { time: false } },
      axes: [
        { ...axis(), incrs: TIME_TICK_STEPS, values: (_plot, ticks) => ticks.map(gameTime) },
        axis(),
      ],
      series: [
        { label: "Time", value: (_plot, value) => (value === null ? "–" : gameTime(value)) },
        ...lines.map((line) => ({
          label: line.label,
          stroke: line.color,
          width: 2,
          dash: line.isDashed ? DASH : undefined,
        })),
      ],
      plugins: bands ? [bandsPlugin(bands)] : [],
    };
  }

  onMount(() => {
    const data: uPlot.AlignedData = [seconds, ...lines.map((line) => line.values)];
    const plot = new uPlot(options(container.clientWidth), data, container);
    const observer = new ResizeObserver(() =>
      plot.setSize({ width: container.clientWidth, height }),
    );
    observer.observe(container);
    return () => {
      observer.disconnect();
      plot.destroy();
    };
  });
</script>

<section class="panel">
  <h3 class="heading">{title}</h3>
  <div bind:this={container}></div>
</section>

<style>
  section {
    padding: var(--space-2) var(--space-3);
  }
</style>
