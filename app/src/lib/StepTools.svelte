<script lang="ts">
  import { parsePastedSteps, shiftSteps, type StepDraft } from "./buildEdit";
  import { parseGameTime } from "./format";

  /** `onPasted` runs after pasted steps are added, with the index of the first one. */
  let { steps = $bindable(), onPasted }: { steps: StepDraft[]; onPasted: (firstIndex: number) => void } = $props();

  let openTool = $state<"shift" | "paste" | null>(null);
  let shiftFrom = $state("");
  let shiftBy = $state("");
  let pastedText = $state("");

  const shiftFromSeconds = $derived(parseGameTime(shiftFrom));
  /** Whole seconds, with a sign for earlier: "-15", "+10", "10". */
  const shiftBySeconds = $derived(/^[+-]?\d+$/.test(shiftBy.trim()) ? Number(shiftBy.trim()) : null);
  const canShift = $derived(shiftFromSeconds !== null && shiftBySeconds !== null && shiftBySeconds !== 0);
  const pasted = $derived(parsePastedSteps(pastedText));

  function toggle(tool: "shift" | "paste") {
    openTool = openTool === tool ? null : tool;
  }

  function shift() {
    if (shiftFromSeconds === null || shiftBySeconds === null) return;
    steps = shiftSteps(steps, shiftFromSeconds, shiftBySeconds);
    openTool = null;
  }

  function addPasted(isReplacing: boolean) {
    const firstIndex = isReplacing ? 0 : steps.length;
    steps = isReplacing ? pasted.steps : [...steps, ...pasted.steps];
    pastedText = "";
    openTool = null;
    onPasted(firstIndex);
  }
</script>

<div class="tool-buttons">
  <button aria-expanded={openTool === "shift"} onclick={() => toggle("shift")}>Shift times…</button>
  <button aria-expanded={openTool === "paste"} onclick={() => toggle("paste")}>Paste steps…</button>
</div>

{#if openTool === "shift"}
  <div class="tool">
    <label>Move the steps from <input class="time" bind:value={shiftFrom} placeholder="m:ss" /></label>
    <label>by <input class="time" bind:value={shiftBy} placeholder="+10" /> seconds</label>
    <button class="primary" onclick={shift} disabled={!canShift}>Shift</button>
    <button onclick={() => (openTool = null)}>Cancel</button>
    <p class="muted hint">E.g. from 1:27 by +12 when your Nexus goes down later: every step from then on moves with it. Use -15 to move them earlier.</p>
  </div>
{:else if openTool === "paste"}
  <div class="tool paste">
    <p class="muted hint">
      One step per line with its time, as build order sites list them: <code>14  0:18  Pylon</code>. The supply is optional;
      notes in brackets are left out. Only the key steps are spoken afterwards.
    </p>
    <textarea rows="8" bind:value={pastedText} aria-label="Pasted build order" placeholder="14  0:18  Pylon&#10;16  0:40  Gateway"></textarea>
    <div class="paste-actions">
      {#if pastedText.trim() !== ""}
        <span>
          {pasted.steps.length} {pasted.steps.length === 1 ? "step" : "steps"}
          {#if pasted.skippedLines.length > 0}
            <span class="warn">· skipped line {pasted.skippedLines.join(", ")} (no m:ss time)</span>
          {/if}
        </span>
      {/if}
      <button class="primary" onclick={() => addPasted(true)} disabled={pasted.steps.length === 0}>Replace steps</button>
      <button onclick={() => addPasted(false)} disabled={pasted.steps.length === 0}>Add to steps</button>
      <button onclick={() => (openTool = null)}>Cancel</button>
    </div>
  </div>
{/if}

<style>
  .tool-buttons {
    display: flex;
    gap: var(--space-2);
  }
  /* On its own row below the toolbar's controls. */
  .tool {
    order: 1;
    flex-basis: 100%;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--panel-solid);
  }
  .paste {
    flex-direction: column;
    align-items: stretch;
  }
  .paste textarea {
    font-family: ui-monospace, monospace;
    font-size: 13px;
  }
  .paste-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  .paste-actions span {
    margin-right: auto;
  }
  .time {
    width: 5em;
    font-variant-numeric: tabular-nums;
  }
  .hint {
    flex-basis: 100%;
    margin: 0;
    font-size: 12px;
  }
</style>
