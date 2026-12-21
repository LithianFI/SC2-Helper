<script lang="ts" module>
  export interface TimelineLane {
    label: string;
    ranges: TimeRange[];
    color: string;
  }
</script>

<script lang="ts">
  import type { TimeRange } from "./api";
  import { gameTime } from "./format";
  import { useTimeCursor } from "./timeCursor";
  import { COMPACT_AXIS_WIDTH, COMPACT_RIGHT_PAD } from "./TimeChart.svelte";

  /** `compact`: no panel, and the lanes line up with compact time charts stacked below. */
  let {
    durationSeconds,
    lanes,
    compact = false,
  }: { durationSeconds: number; lanes: TimelineLane[]; compact?: boolean } = $props();

  const TICK_SECONDS = 60;
  /** Space between a lane's label and its track (the .lane gap). */
  const LABEL_GAP = 12;
  const PERCENT = 100;

  const ticks = $derived(
    Array.from({ length: Math.floor(durationSeconds / TICK_SECONDS) + 1 }, (_, index) => index * TICK_SECONDS),
  );

  /** The game page's moment: marked on every lane, moved by a click on one. */
  const cursor = useTimeCursor();

  /** A click moves the moment; dragging scrubs. */
  function press(event: PointerEvent) {
    if (cursor === null || event.button !== 0) return;
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    pick(event);
  }

  function drag(event: PointerEvent) {
    if ((event.currentTarget as HTMLElement).hasPointerCapture(event.pointerId)) pick(event);
  }

  function pick(event: PointerEvent) {
    if (cursor === null) return;
    const track = (event.currentTarget as HTMLElement).getBoundingClientRect();
    const share = Math.min(Math.max((event.clientX - track.left) / track.width, 0), 1);
    cursor.seconds = Math.round(share * durationSeconds);
  }

  const position = (seconds: number) => `${(seconds / durationSeconds) * PERCENT}%`;
  const width = (range: TimeRange) => `${((range.endSeconds - range.startSeconds) / durationSeconds) * PERCENT}%`;
  const describe = (range: TimeRange) =>
    `${gameTime(range.startSeconds)}–${gameTime(range.endSeconds)} (${Math.round(range.endSeconds - range.startSeconds)}s)`;
</script>

<section
  class:panel={!compact}
  class:compact
  style:--label-width={compact ? `${COMPACT_AXIS_WIDTH - LABEL_GAP}px` : undefined}
  style:padding-right={compact ? `${COMPACT_RIGHT_PAD}px` : undefined}
>
  {#each lanes as lane (lane.label)}
    <div class="lane">
      <span class="label">{lane.label}</span>
      <!-- Keyboard users move the moment with the game state's slider. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="track" class:pickable={cursor !== null} onpointerdown={press} onpointermove={drag}>
        {#each lane.ranges as range, index (index)}
          <span
            class="range"
            style:left={position(range.startSeconds)}
            style:width={width(range)}
            style:background={lane.color}
            title={describe(range)}
          ></span>
        {/each}
        {#if cursor !== null}<span class="cursor" style:left={position(cursor.seconds)}></span>{/if}
      </div>
    </div>
  {/each}
  {#if !compact}
    <div class="lane">
      <span class="label"></span>
      <div class="axis">
        {#each ticks as tick (tick)}
          <span class="tick" style:left={position(tick)}>{gameTime(tick)}</span>
        {/each}
      </div>
    </div>
  {/if}
</section>

<style>
  section {
    padding: var(--space-3);
  }
  .compact {
    padding: 0;
  }
  .lane {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 6px;
  }
  .compact .lane {
    margin-bottom: 4px;
  }
  .label {
    width: var(--label-width, 110px);
    flex-shrink: 0;
    color: var(--muted);
    font-size: 13px;
  }
  .track,
  .axis {
    position: relative;
    flex: 1;
    height: 16px;
  }
  .compact .track {
    height: 12px;
  }
  .compact .label {
    font-size: 12px;
    text-align: right;
    white-space: nowrap;
  }
  .track {
    background: var(--bg);
    border-radius: 3px;
  }
  .range {
    position: absolute;
    top: 0;
    bottom: 0;
    min-width: 2px;
    opacity: 0.75;
    border-radius: 2px;
  }
  .pickable {
    cursor: pointer;
  }
  .cursor {
    position: absolute;
    top: -2px;
    bottom: -2px;
    width: 1px;
    background: var(--time-cursor);
    pointer-events: none;
  }
  .tick {
    position: absolute;
    transform: translateX(-50%);
    font-size: 11px;
    color: var(--muted);
  }
</style>
