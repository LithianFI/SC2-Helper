<script lang="ts">
  import { CROWDED_GAP_SECONDS, type Cue } from "./cueDensity";
  import { gameTime } from "./format";
  import Info from "./Info.svelte";

  /** `cues` in time order; `lastSeconds` is the build's last step, spoken or not; after
   * `untilSeconds`, if set, steps are only shown. */
  let { cues, lastSeconds, untilSeconds }: { cues: Cue[]; lastSeconds: number; untilSeconds: number | null } =
    $props();

  /** A short build still gets a strip wide enough to read. */
  const MIN_SPAN_SECONDS = 120;
  const SECONDS_PER_MINUTE = 60;

  const spanSeconds = $derived(
    Math.ceil(Math.max(lastSeconds, MIN_SPAN_SECONDS) / SECONDS_PER_MINUTE) * SECONDS_PER_MINUTE,
  );
  const minutes = $derived(Array.from({ length: spanSeconds / SECONDS_PER_MINUTE + 1 }, (_, minute) => minute));
  const crowdedCount = $derived(cues.filter((cue) => cue.isCrowded).length);
  const percent = (seconds: number) => `${(seconds / spanSeconds) * 100}%`;
</script>

<div class="cue-strip">
  <p class="summary">
    <span class="heading">Spoken cues</span>
    {cues.length}
    {#if crowdedCount > 0}<span class="warn">· {crowdedCount} close together</span>{/if}
    <Info
      label="Spoken cues"
      text={`Each mark is one cue as Live speaks it: steps within a few seconds of each other are joined into one phrase. Marks in yellow are less than ${CROWDED_GAP_SECONDS} s from the next or last cue; silence a step there or move it. Hover a mark to hear what it says.`}
    />
  </p>
  <!-- The table lists the same steps, so the marks are for the eye only. -->
  <div class="track" aria-hidden="true">
    {#each minutes as minute (minute)}
      <span class="minute" style:left={percent(minute * SECONDS_PER_MINUTE)}>{minute}:00</span>
    {/each}
    {#if untilSeconds !== null && untilSeconds < spanSeconds}
      <span class="quiet-span" style:left={percent(untilSeconds)} title={`Not spoken after ${gameTime(untilSeconds)}`}></span>
    {/if}
    {#each cues as cue (cue.atSeconds)}
      <span
        class="mark"
        class:crowded={cue.isCrowded}
        style:left={percent(cue.atSeconds)}
        title={`${gameTime(cue.atSeconds)} “${cue.phrase}”`}
      ></span>
    {/each}
  </div>
</div>

<style>
  .cue-strip {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    /* The minute labels hang below the track. */
    padding-bottom: 14px;
  }
  .summary {
    margin: 0;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: 12px;
  }
  .summary .heading {
    margin: 0;
  }
  .track {
    position: relative;
    height: 30px;
    /* Room for the first and last minutes' labels. */
    margin: 0 var(--space-4);
    border-bottom: 1px solid var(--border-strong);
  }
  .minute {
    position: absolute;
    bottom: -16px;
    transform: translateX(-50%);
    font-size: 11px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .minute::before {
    content: "";
    position: absolute;
    left: 50%;
    top: -5px;
    height: 4px;
    border-left: 1px solid var(--border-strong);
  }
  /* Shown-only time after "speak until": hatched, so it doesn't rely on colour alone. */
  .quiet-span {
    position: absolute;
    top: 0;
    bottom: 0;
    right: 0;
    border-left: 2px solid var(--muted);
    background: repeating-linear-gradient(135deg, var(--row-hover) 0 4px, transparent 4px 8px);
  }
  .mark {
    position: absolute;
    bottom: 0;
    width: 4px;
    height: 16px;
    margin-left: -2px;
    border-radius: 1px;
    background: var(--accent);
  }
  .mark.crowded {
    height: 24px;
    background: var(--warn);
  }
  .mark:hover {
    box-shadow: var(--accent-glow);
  }
</style>
