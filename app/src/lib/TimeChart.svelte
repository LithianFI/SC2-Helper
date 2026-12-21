<script lang="ts" module>
  const DEFAULT_HEIGHT = 200;
  /** In a compact stack, every chart's value axis is this wide and its plot ends this far from the
   * right, so the plots line up with each other and with the timeline lanes. */
  export const COMPACT_AXIS_WIDTH = 96;
  export const COMPACT_RIGHT_PAD = 12;

  export interface ChartLine {
    label: string;
    /** Null leaves a gap. */
    values: (number | null)[];
    color: string;
    isDashed?: boolean;
    /** A reference line (e.g. 50%) whose value isn't worth reading out. */
    isGuide?: boolean;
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
    compact = false,
    xMax = null,
    showTimeAxis = true,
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
    /** For a stack of charts: no panel; the values at the page's moment beside the title instead
     * of a hover legend; a fixed-width value axis; hover shown on every compact chart. */
    compact?: boolean;
    /** The time axis runs from 0 to this, so stacked charts share it; by default it fits the data. */
    xMax?: number | null;
    showTimeAxis?: boolean;
  } = $props();

  const DASH = [6, 4];
  /** Compact charts share hovering, so the hovered moment shows on all of them. */
  const SYNC_KEY = "game-charts";
  const COMPACT_PADDING: uPlot.Padding = [6, COMPACT_RIGHT_PAD, 0, 0];
  /** Time-axis tick steps in seconds, so ticks land on whole minutes. */
  const TIME_TICK_STEPS = [30, 60, 120, 300, 600];

  let container: HTMLDivElement;
  let plot: uPlot | null = null;
  /** The game page's moment: marked with a line, moved by a click. */
  const cursor = useTimeCursor();

  /** The latest moment a click can pick: the axis's end. */
  const lastSecond = $derived(xMax ?? seconds[seconds.length - 1] ?? 0);

  /** Each line's value at the page's moment: its last sample by then. */
  const readout = $derived.by(() => {
    if (!compact || !cursor) return [];
    const at = cursor.seconds;
    let index = -1;
    for (let i = 0; i < seconds.length && seconds[i] <= at; i++) index = i;
    return lines
      .filter((line) => !line.isGuide)
      .map((line) => {
        const value = index === -1 ? null : line.values[index];
        return {
          label: line.label,
          color: line.color,
          text: value === null || value === undefined ? "–" : `${Math.round(value).toLocaleString("en-US")}${yUnit}`,
        };
      });
  });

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

  function timeAxis(): uPlot.Axis {
    const shown = { ...axis(), incrs: TIME_TICK_STEPS, values: (_plot: uPlot, ticks: number[]) => ticks.map(gameTime) };
    // Hidden labels still leave the grid, so stacked charts keep their minute lines.
    return showTimeAxis ? shown : { ...shown, size: 0, ticks: { show: false }, values: (_plot, ticks) => ticks.map(() => "") };
  }

  function valueAxis(): uPlot.Axis {
    const base = yUnit === "" ? axis() : { ...axis(), values: (_plot: uPlot, ticks: number[]) => ticks.map((tick) => `${tick}${yUnit}`) };
    return compact ? { ...base, size: COMPACT_AXIS_WIDTH } : base;
  }

  function options(width: number): uPlot.Options {
    return {
      width,
      height,
      cursor: { drag: { x: false, y: false }, ...(compact ? { sync: { key: SYNC_KEY } } : {}) },
      legend: { show: !compact },
      ...(compact ? { padding: COMPACT_PADDING } : {}),
      scales: {
        x: { time: false, ...(xMax === null ? {} : { range: [0, xMax] as uPlot.Range.MinMax }) },
        ...(yRange ? { y: { range: yRange } } : {}),
      },
      axes: [timeAxis(), valueAxis()],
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
    const pick = (event: PointerEvent) => {
      if (!cursor) return;
      const seconds = Math.round(created.posToVal(event.offsetX, "x"));
      cursor.seconds = Math.min(Math.max(seconds, 0), Math.floor(lastSecond));
    };
    // A click moves the moment; dragging scrubs.
    const press = (event: PointerEvent) => {
      if (event.button !== 0) return;
      created.over.setPointerCapture(event.pointerId);
      pick(event);
    };
    const drag = (event: PointerEvent) => {
      if (created.over.hasPointerCapture(event.pointerId)) pick(event);
    };
    created.over.addEventListener("pointerdown", press);
    created.over.addEventListener("pointermove", drag);
    return () => {
      created.over.removeEventListener("pointerdown", press);
      created.over.removeEventListener("pointermove", drag);
      observer.disconnect();
      created.destroy();
      plot = null;
    };
  });
</script>

<section class:panel={!compact} class:compact>
  {#if compact}
    <h3 class="heading compact-title">
      <span>{title}</span>
      {#each readout as entry (entry.label)}
        <span class="reading"><span style:color={entry.color}>■</span> {entry.label} <span class="num">{entry.text}</span></span>
      {/each}
    </h3>
  {:else}
    <h3 class="heading">{title}</h3>
  {/if}
  <div bind:this={container} class:pickable={cursor !== null}></div>
</section>

<style>
  .panel {
    padding: var(--space-2) var(--space-3);
  }
  .compact-title {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--space-4);
    margin: 0 0 2px;
  }
  .reading {
    text-transform: none;
    letter-spacing: normal;
    font-weight: normal;
    color: var(--text);
    white-space: nowrap;
  }
  .reading .num {
    font-variant-numeric: tabular-nums;
  }
  .pickable :global(.u-over) {
    cursor: pointer;
  }
</style>
