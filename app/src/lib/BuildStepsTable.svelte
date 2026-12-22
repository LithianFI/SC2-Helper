<script lang="ts">
  import { keyBuildSteps, spokenStepTexts } from "./api";
  import {
    effectiveUnit,
    emptyStep,
    isSpoken,
    normalizeName,
    splitCount,
    stepProblem,
    type StepDraft,
  } from "./buildEdit";
  import { spokenCues } from "./cueDensity";
  import CueStrip from "./CueStrip.svelte";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { parseGameTime } from "./format";
  import Info from "./Info.svelte";
  import StepTools from "./StepTools.svelte";

  /** `speakUntil`: m:ss after which steps are only shown, or empty. `knownNames`: normalized names
   * the replay checker knows. */
  let {
    steps = $bindable(),
    speakUntil = $bindable(),
    knownNames,
  }: { steps: StepDraft[]; speakUntil: string; knownNames: Set<string> } = $props();

  const UNCHECKED_NOTE = "Not checked against replays: not a unit, structure or upgrade the checker knows";

  /** What each step's cue says, by index; from the app, so it matches Live word for word. */
  let spoken = $state<string[]>([]);
  /** Shows the Unit and Count columns, which only the replay check uses. */
  let isShowingChecks = $state(false);
  let error = $state<Failure | null>(null);

  $effect(() => {
    const wording = steps.map((step) => ({ text: step.text, say: step.say }));
    let isCurrent = true;
    spokenStepTexts(wording).then(
      (texts) => {
        if (isCurrent) spoken = texts;
      },
      (failure) => (error = describeFailure("Could not work out what the cues say.", failure)),
    );
    return () => (isCurrent = false);
  });

  const spokenCount = $derived(steps.filter((step) => isSpoken(step, speakUntil)).length);
  const markedCount = $derived(steps.filter((step) => step.speak).length);
  const untilSeconds = $derived(parseGameTime(speakUntil));
  const isUntilInvalid = $derived(speakUntil.trim() !== "" && untilSeconds === null);
  const timed = $derived(
    steps
      .map((step, index) => ({ step, index, atSeconds: parseGameTime(step.time) }))
      .filter((entry): entry is typeof entry & { atSeconds: number } => entry.atSeconds !== null)
      .sort((a, b) => a.atSeconds - b.atSeconds),
  );
  const cues = $derived(
    spokenCues(
      timed
        .filter(({ step }) => isSpoken(step, speakUntil) && step.text.trim() !== "")
        .map(({ step, index, atSeconds }) => ({ atSeconds, spoken: spoken[index] ?? step.text })),
    ),
  );
  const lastSeconds = $derived(timed.at(-1)?.atSeconds ?? 0);

  /** Marks the key steps spoken and the rest silent, from `fromIndex` on (earlier ones keep
   * their marks, though they still count as seen for repeats). */
  async function speakKeyStepsOnly(fromIndex = 0) {
    const units = steps.map(effectiveUnit);
    try {
      const flags = await keyBuildSteps(units);
      // Steps added or removed meanwhile: the answer is for another list.
      if (flags.length !== steps.length) return;
      flags.forEach((speak, index) => {
        if (index >= fromIndex) steps[index].speak = speak;
      });
      error = null;
    } catch (failure) {
      error = describeFailure("Could not pick the key steps.", failure);
    }
  }

  function speakAll() {
    for (const step of steps) step.speak = true;
  }

  function addStep() {
    steps.push(emptyStep(steps.at(-1)?.time ?? "0:00"));
  }
</script>

<div class="toolbar">
  <span><strong>{spokenCount}</strong> <span class="muted">of {steps.length} spoken</span></span>
  <button
    onclick={() => speakKeyStepsOnly()}
    title="Speak tech, expansions, production, upgrades and the first of each unit; only show supply, gas, workers, Chrono Boost and repeated units"
  >
    Key steps only
  </button>
  <button onclick={speakAll} disabled={markedCount === steps.length}>Speak all</button>
  <label class="until">
    Until
    <input
      class="time-input"
      bind:value={speakUntil}
      placeholder="all game"
      class:invalid={isUntilInvalid}
      aria-invalid={isUntilInvalid}
      aria-label="Speak steps until"
    />
    <Info
      label="Speak steps until"
      text="Steps after this time are shown on Live and the overlay but not spoken, e.g. 5:00 once the opening is done. Reminders are still spoken. Empty: all game."
    />
  </label>
  <span class="spacer"></span>
  <StepTools bind:steps onPasted={speakKeyStepsOnly} />
  <label>
    <input type="checkbox" bind:checked={isShowingChecks} />
    Replay check columns
    <Info
      label="Replay check columns"
      text="Unit and Count: what a step is checked against in your replays. Empty: taken from the text, with a ×N at its end as the count."
      align="end"
    />
  </label>
</div>
{#if error}<ErrorNote failure={error} />{/if}

<CueStrip {cues} {lastSeconds} {untilSeconds} />

<table class="data-table">
  <colgroup>
    <col class="time-column" />
    <col class="supply-column" />
    <col />
    <col class="say-column" />
    <col class="speak-column" />
    {#if isShowingChecks}
      <col class="unit-column" />
      <col class="count-column" />
    {/if}
    <col class="actions-column" />
  </colgroup>
  <thead>
    <tr>
      <th><span class="nowrap">Time<Info label="Time" text="Steps are sorted by time when saved." /></span></th>
      <th>
        <span class="nowrap">Supply<Info
          label="Supply"
          text="Optional: your supply when you start the step, e.g. 14 for “14 Pylon”. Shown in Live and on the overlay, not spoken."
        /></span>
      </th>
      <th>Step</th>
      <th>
        <span class="nowrap">Spoken as<Info
          label="Spoken as"
          text="What the cue says. Empty: the step in short, as shown in grey (“Cybernetics Core” is “Core”, “Gateway ×3” is “3 Gates”)."
        /></span>
      </th>
      <th><span class="sr-only">Speak</span></th>
      {#if isShowingChecks}
        <th>
          <span class="nowrap">Unit<Info
            label="Unit"
            text="What the step is checked against in replays. Empty: taken from the text. ⚠ marks names the checker doesn't know."
          /></span>
        </th>
        <th><span class="nowrap">Count<Info label="Count" text="Empty: from a ×N at the end of the text, else 1." align="end" /></span></th>
      {/if}
      <th></th>
    </tr>
  </thead>
  <tbody>
    {#each steps as step, index (index)}
      {@const isUnchecked = step.text.trim() !== "" && !knownNames.has(normalizeName(effectiveUnit(step)))}
      {@const isAfterUntil = step.speak && !isSpoken(step, speakUntil)}
      <tr class:invalid={stepProblem(step) !== null} class:silent={!isSpoken(step, speakUntil)}>
        <td><input class="quiet num-input" bind:value={step.time} placeholder="m:ss" aria-label="Time" /></td>
        <td><input class="quiet num-input" bind:value={step.supply} inputmode="numeric" aria-label="Supply" /></td>
        <td class="text-cell">
          <!-- Marked rather than labelled, so rows keep one height. -->
          <input
            class="quiet"
            class:unchecked={isUnchecked && !isShowingChecks}
            bind:value={step.text}
            aria-label="Step"
            title={isUnchecked ? UNCHECKED_NOTE : ""}
          />
          {#if isUnchecked && !isShowingChecks}<span class="flag warn mark" aria-hidden="true">⚠&#xFE0E;</span>{/if}
        </td>
        <td>
          <input
            class="quiet"
            bind:value={step.say}
            placeholder={isAfterUntil ? `not spoken after ${speakUntil}` : step.speak ? (spoken[index] ?? "") : "not spoken"}
            aria-label="Spoken as"
          />
        </td>
        <td>
          <button
            class="icon speak"
            aria-pressed={step.speak}
            aria-label="Speak this step"
            title={step.speak ? "Spoken. Click to only show it." : "Shown, not spoken. Click to speak it."}
            onclick={() => (step.speak = !step.speak)}
          >
            {@render speakerIcon(step.speak)}
          </button>
        </td>
        {#if isShowingChecks}
          <td class="text-cell">
            <input
              class="quiet"
              class:unchecked={isUnchecked}
              list="known-units"
              bind:value={step.unit}
              placeholder={splitCount(step.text)[0]}
              aria-label="Unit"
              title={isUnchecked ? UNCHECKED_NOTE : ""}
            />
            {#if isUnchecked}<span class="flag warn mark" aria-hidden="true">⚠&#xFE0E;</span>{/if}
          </td>
          <td>
            <input class="quiet num-input" bind:value={step.count} placeholder={String(splitCount(step.text)[1])} aria-label="Count" />
          </td>
        {/if}
        <td class="row-actions">
          <button class="icon" title="Duplicate step" aria-label="Duplicate step" onclick={() => steps.splice(index + 1, 0, { ...step })}>⧉</button>
          <button class="icon" title="Remove step" aria-label="Remove step" onclick={() => steps.splice(index, 1)}>✕</button>
        </td>
      </tr>
    {/each}
  </tbody>
</table>
<button class="add" onclick={addStep}>Add step</button>

{#snippet speakerIcon(isOn: boolean)}
  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
    <path d="M2 6h3l4-3v10l-4-3H2z" fill="currentColor" />
    {#if isOn}
      <path d="M11 5.5a3.5 3.5 0 0 1 0 5M12.5 3.5a6 6 0 0 1 0 9" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    {:else}
      <path d="M11 6l4 4M15 6l-4 4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
    {/if}
  </svg>
{/snippet}

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
    margin-bottom: var(--space-3);
  }
  .toolbar label {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .spacer {
    flex: 1;
  }
  .time-input {
    width: 5.5em;
    font-variant-numeric: tabular-nums;
  }
  .time-input.invalid {
    border-color: var(--loss);
  }
  table {
    table-layout: fixed;
    margin-top: var(--space-2);
  }
  th {
    padding: 4px;
  }
  td {
    padding: 1px 4px;
  }
  td input {
    width: 100%;
    box-sizing: border-box;
  }
  .num-input {
    font-variant-numeric: tabular-nums;
  }
  tr.invalid input {
    border-bottom-color: var(--loss);
  }
  /* Silent steps stay readable but step back, so the spoken ones stand out. */
  tr.silent input {
    color: var(--muted);
  }
  .speak {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--accent);
    border-color: transparent;
    background: transparent;
  }
  tr.silent .speak {
    color: var(--muted);
  }
  .speak:hover:not(:disabled) {
    border-color: var(--edge-control-hover);
  }
  input.unchecked {
    border-bottom-color: var(--warn);
    padding-right: 22px;
  }
  .text-cell {
    position: relative;
  }
  .mark {
    position: absolute;
    right: 11px;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
  }
  .row-actions {
    white-space: nowrap;
  }
  .row-actions .icon {
    border-color: transparent;
    background: transparent;
    color: var(--muted);
  }
  .row-actions .icon:hover:not(:disabled) {
    color: var(--text);
    border-color: var(--edge-control-hover);
  }
  .time-column {
    width: 5.5em;
  }
  .supply-column {
    width: 6.5em;
  }
  .say-column {
    width: 24%;
  }
  .speak-column {
    width: 2.75em;
  }
  .unit-column {
    width: 18%;
  }
  .count-column {
    width: 4.5em;
  }
  .actions-column {
    width: 5.5em;
  }
  .add {
    margin-top: var(--space-2);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
