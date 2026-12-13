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

  let { durationSeconds, lanes }: { durationSeconds: number; lanes: TimelineLane[] } = $props();

  const TICK_SECONDS = 60;
  const PERCENT = 100;

  const ticks = $derived(
    Array.from({ length: Math.floor(durationSeconds / TICK_SECONDS) + 1 }, (_, index) => index * TICK_SECONDS),
  );

  const position = (seconds: number) => `${(seconds / durationSeconds) * PERCENT}%`;
  const width = (range: TimeRange) => `${((range.endSeconds - range.startSeconds) / durationSeconds) * PERCENT}%`;
  const describe = (range: TimeRange) =>
    `${gameTime(range.startSeconds)}–${gameTime(range.endSeconds)} (${Math.round(range.endSeconds - range.startSeconds)}s)`;
</script>

<section>
  {#each lanes as lane (lane.label)}
    <div class="lane">
      <span class="label">{lane.label}</span>
      <div class="track">
        {#each lane.ranges as range, index (index)}
          <span
            class="range"
            style:left={position(range.startSeconds)}
            style:width={width(range)}
            style:background={lane.color}
            title={describe(range)}
          ></span>
        {/each}
      </div>
    </div>
  {/each}
  <div class="lane">
    <span class="label"></span>
    <div class="axis">
      {#each ticks as tick (tick)}
        <span class="tick" style:left={position(tick)}>{gameTime(tick)}</span>
      {/each}
    </div>
  </div>
</section>

<style>
  section {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 10px 12px;
  }
  .lane {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 6px;
  }
  .label {
    width: 110px;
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
  .tick {
    position: absolute;
    transform: translateX(-50%);
    font-size: 11px;
    color: var(--muted);
  }
</style>
