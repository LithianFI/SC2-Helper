<script lang="ts">
  import { untrack } from "svelte";
  import type { GamePhases, GameTime } from "./api";
  import Info from "./Info.svelte";

  /** Which part of each game the stats cover; the same choice on every tab. */
  let { time, phases, onChange }: { time: GameTime; phases: GamePhases; onChange: (time: GameTime) => void } =
    $props();

  /** Longer than any real game; mirrors `game_time.rs`. */
  const MAX_MINUTE = 120;
  const DEFAULT_CUSTOM = { fromMinute: 4, toMinute: 8 };

  const choices = $derived([
    { kind: "whole", label: "Whole game" },
    { kind: "early", label: `Early (0–${phases.midFromMinute} min)` },
    { kind: "mid", label: `Mid (${phases.midFromMinute}–${phases.lateFromMinute} min)` },
    { kind: "late", label: `Late (${phases.lateFromMinute}+ min)` },
    { kind: "custom", label: "Minutes…" },
  ]);

  // Typed text, so a half-typed range doesn't apply until it reads right.
  let fromText = $state(untrack(() => String(time.kind === "custom" ? time.fromMinute : DEFAULT_CUSTOM.fromMinute)));
  let toText = $state(
    untrack(() => (time.kind === "custom" ? (time.toMinute === null ? "" : String(time.toMinute)) : String(DEFAULT_CUSTOM.toMinute))),
  );

  const asMinute = (text: string) => (/^\d+$/.test(text.trim()) ? Number(text.trim()) : null);
  const customProblem = $derived.by(() => {
    const from = asMinute(fromText);
    const to = toText.trim() === "" ? null : asMinute(toText);
    if (from === null || from >= MAX_MINUTE) return "From must be a minute, 0 or more.";
    if (toText.trim() !== "" && (to === null || to <= from || to > MAX_MINUTE)) return "To must be after From.";
    return null;
  });

  function choose(kind: string) {
    if (kind === "custom") applyCustom();
    else onChange({ kind } as GameTime);
  }

  function applyCustom() {
    const from = asMinute(fromText);
    if (customProblem !== null || from === null) return;
    onChange({ kind: "custom", fromMinute: from, toMinute: toText.trim() === "" ? null : asMinute(toText) });
  }
</script>

<span class="picker">
  <label>
    <span class="nowrap">Game time<Info
      label="Game time"
      text="Which part of each game the stats cover, here and on the other tabs. Pro benchmarks use the same part. Timings and worker counts at set times don't change. Phases are set in Settings."
    /></span>
    <select value={time.kind} onchange={(event) => choose(event.currentTarget.value)}>
      {#each choices as choice (choice.kind)}<option value={choice.kind}>{choice.label}</option>{/each}
    </select>
  </label>
  {#if time.kind === "custom"}
    <label class="minutes">
      <input
        bind:value={fromText}
        onchange={applyCustom}
        aria-label="From minute"
        aria-invalid={customProblem !== null}
        class:invalid={customProblem !== null}
      />
      to
      <input
        bind:value={toText}
        onchange={applyCustom}
        placeholder="end"
        aria-label="To minute (empty: end of game)"
        aria-invalid={customProblem !== null}
        class:invalid={customProblem !== null}
      />
      min
    </label>
    {#if customProblem}<span class="error">{customProblem}</span>{/if}
  {/if}
</span>

<style>
  .picker,
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .minutes input {
    width: 3.5em;
  }
  input.invalid {
    border-color: var(--loss);
  }
</style>
