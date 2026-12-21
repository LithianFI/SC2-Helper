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
  import type { TimeCursor } from "./timeCursor";
  import { gameTime } from "./format";
  import { CHART } from "./theme";
  import { useTimeCursor } from "./timeCursor";

  let {
    title,
    seconds,
    lines,
    bands = null,
    height = DEFAULT_HEIGHT,
    yRange = null,
    yUnit = "",
  }: {
    title: string;
    seconds: number[];
    lines: ChartLine[];
    bands?: ChartBands | null;
    height?: number;
    /** A fixed value axis, e.g. 0–100 for percentages; by default it fits the values. */
    yRange?: [number, number] | null;
    /** Appended to the value axis's labels, e.g. "%". */
    yUnit?: string;
  } = $props();

  const DASH = [6, 4];
  /** Time-axis tick steps in seconds, so ticks land on whole minutes. */
  const TIME_TICK_STEPS = [30, 60, 120, 300, 600];

  let container: HTMLDivElement;
  let plot: uPlot | null = null;
  /** The game page's moment: marked with a line, moved by a click. */
  const cursor = useTimeCursor();

  /** Draws the cursor's moment as a vertical line over the plot. */
  function cursorPlugin(shared: TimeCursor): uPlot.Plugin {
    return {
      hooks: {
        draw: (drawn) => {
          const { ctx, bbox } = drawn;
          const x = drawn.valToPos(shared.seconds, "x", true);
          if (x < bbox.left || x > bbox.left + bbox.width) return;
          ctx.save();
          ctx.strokeStyle = CHART.timeCursor;
          ctx.lineWidth = devicePixelRatio;
          ctx.beginPath();
          ctx.moveTo(x, bbox.top);
          ctx.lineTo(x, bbox.top + bbox.height);
          ctx.stroke();
          ctx.restore();
        },
      },
    };
  }

  $effect(() => {
    // Read here so the chart redraws when the moment moves.
    void cursor?.seconds;
    plot?.redraw(false, false);
  });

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
      scales: { x: { time: false }, ...(yRange ? { y: { range: yRange } } : {}) },
      axes: [
        { ...axis(), incrs: TIME_TICK_STEPS, values: (_plot, ticks) => ticks.map(gameTime) },
        yUnit === "" ? axis() : { ...axis(), values: (_plot, ticks) => ticks.map((tick) => `${tick}${yUnit}`) },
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
      plugins: [...(bands ? [bandsPlugin(bands)] : []), ...(cursor ? [cursorPlugin(cursor)] : [])],
    };
  }

  onMount(() => {
    const data: uPlot.AlignedData = [seconds, ...lines.map((line) => line.values)];
    const created = new uPlot(options(container.clientWidth), data, container);
    plot = created;
    const observer = new ResizeObserver(() => created.setSize({ width: container.clientWidth, height }));
    observer.observe(container);
    const pick = (event: MouseEvent) => {
      if (cursor) cursor.seconds = Math.max(0, Math.round(created.posToVal(event.offsetX, "x")));
    };
    created.over.addEventListener("click", pick);
    return () => {
      created.over.removeEventListener("click", pick);
      observer.disconnect();
      created.destroy();
      plot = null;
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
