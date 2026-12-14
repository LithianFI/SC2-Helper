<script lang="ts">
  import { onMount } from "svelte";
  import {
    cueSettings,
    generalReminders,
    listBuilds,
    selectBuild,
    setCueSettings,
    type Build,
    type BuildsView,
    type CueSettings,
    type LiveAlign,
    type Reminder,
  } from "./api";
  import { describeSchedule, nextReminder } from "./reminders";
  import { gameTime } from "./format";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** `liveMatchup` and `clock` come from the running game; both null outside one. `align` is the Live
   * tab's layout, chosen here with the other Live options (the page arranges itself by it). */
  let {
    liveMatchup,
    clock,
    align,
    onAlignChange,
  }: {
    liveMatchup: string | null;
    clock: number | null;
    align: LiveAlign;
    onAlignChange: (next: LiveAlign) => void;
  } = $props();

  /** Steps due within this many seconds are highlighted as coming up. */
  const SOON_SECONDS = 20;
  const MAX_LEAD_SECONDS = 30;
  /** The next reminder shows from this long before it is due… */
  const REMINDER_SHOWN_BEFORE_SECONDS = 30;
  /** …until this long after, as "now". */
  const REMINDER_SHOWN_AFTER_SECONDS = 5;

  let cues = $state<CueSettings | null>(null);

  let view = $state<BuildsView | null>(null);
  let general = $state<Reminder[]>([]);
  let loadError = $state<Failure | null>(null);
  let previewMatchup = $state<string | null>(null);
  let pickedIds = $state<Record<string, string>>({});
  let list = $state<HTMLOListElement | null>(null);

  const matchups = $derived([...new Set(view?.builds.map((build) => build.matchup) ?? [])].sort());
  const matchup = $derived(liveMatchup ?? previewMatchup ?? matchups[0] ?? null);
  const choices = $derived(view?.builds.filter((build) => build.matchup === matchup) ?? []);
  const build = $derived.by((): Build | null => {
    if (!matchup || choices.length === 0) return null;
    const id = pickedIds[matchup] ?? view?.selected[matchup];
    return choices.find((choice) => choice.id === id) ?? choices[0];
  });
  // The step being done now: the last one whose time has come.
  const currentIndex = $derived.by(() => {
    if (!build || clock === null) return -1;
    const now = clock;
    // Steps are sorted by time, so the due ones are a prefix.
    return build.steps.filter((step) => step.atSeconds <= now).length - 1;
  });
  const nextStep = $derived(build?.steps[currentIndex + 1] ?? null);
  const upcomingReminder = $derived.by(() => {
    if (clock === null) return null;
    const next = nextReminder([...(build?.reminders ?? []), ...general], clock - REMINDER_SHOWN_AFTER_SECONDS);
    return next && next.atSeconds - clock <= REMINDER_SHOWN_BEFORE_SECONDS ? next : null;
  });
  const stepAfterNext = $derived(build?.steps[currentIndex + 2] ?? null);

  async function load() {
    try {
      [view, general] = await Promise.all([listBuilds(), generalReminders()]);
      loadError = null;
    } catch (error) {
      loadError = describeFailure("Could not read the build files.", error);
    }
  }

  function pick(id: string) {
    if (!matchup) return;
    pickedIds[matchup] = id;
    selectBuild(matchup, id).catch((error) => (loadError = describeFailure("Could not choose that build.", error)));
  }

  /** Set while the typed lead time is out of range; the saved one stays in use. */
  let isLeadInvalid = $state(false);

  async function saveCues(isMuted: boolean, leadSeconds: number) {
    isLeadInvalid = !Number.isFinite(leadSeconds) || leadSeconds < 0 || leadSeconds > MAX_LEAD_SECONDS;
    if (isLeadInvalid) return;
    try {
      cues = await setCueSettings(isMuted, leadSeconds);
    } catch (error) {
      loadError = describeFailure("Could not save the cue settings.", error);
    }
  }

  function stepClass(index: number, atSeconds: number): string {
    if (clock === null) return "";
    if (index < currentIndex) return "done";
    if (index === currentIndex) return "current";
    return atSeconds - clock <= SOON_SECONDS ? "soon" : "";
  }

  $effect(() => {
    if (currentIndex < 0 || !list) return;
    list.children[currentIndex]?.scrollIntoView({ block: "center", behavior: "smooth" });
  });

  onMount(() => {
    load();
    cueSettings().then(
      (current) => (cues = current),
      (error) => (loadError = describeFailure("Could not load the cue settings.", error)),
    );
  });
</script>

<section>
  <div class="controls">
    {#if liveMatchup}
      <span class="matchup">{liveMatchup}</span>
    {:else}
      <select value={matchup} onchange={(event) => (previewMatchup = event.currentTarget.value)}>
        {#each matchups as option (option)}<option value={option}>{option}</option>{/each}
      </select>
    {/if}
    {#if choices.length > 0}
      <select value={build?.id} onchange={(event) => pick(event.currentTarget.value)}>
        {#each choices as choice (choice.id)}<option value={choice.id}>{choice.name}</option>{/each}
      </select>
    {/if}
    {#if cues}
      <label class="cue">
        <input
          type="checkbox"
          checked={!cues.isMuted}
          onchange={(event) => saveCues(!event.currentTarget.checked, cues!.leadSeconds)}
        />
        Speak cues
      </label>
      <label class="cue" title="How many seconds before a step's time it is spoken (reminders come at their time)">
        <input
          type="number"
          min="0"
          max={MAX_LEAD_SECONDS}
          value={cues.leadSeconds}
          class:invalid={isLeadInvalid}
          aria-invalid={isLeadInvalid}
          onchange={(event) => saveCues(cues!.isMuted, event.currentTarget.valueAsNumber)}
        />
        s ahead
        {#if isLeadInvalid}<span class="error">0 to {MAX_LEAD_SECONDS}</span>{/if}
      </label>
    {/if}
    <label class="cue" title="Puts the build guide on the side nearer your main screen">
      Align
      <select value={align} onchange={(event) => onAlignChange(event.currentTarget.value as LiveAlign)}>
        <option value="left">Left</option>
        <option value="right">Right</option>
      </select>
    </label>
    <button onclick={load} title="Read the build files again">Reload</button>
  </div>
  {#if cues?.speechError}
    <ErrorNote failure={{ summary: "Steps can't be spoken.", detail: cues.speechError }} />
  {/if}

  {#if loadError}<ErrorNote failure={loadError} />{/if}
  {#each view?.errors ?? [] as error (error.path)}
    <ErrorNote failure={{ summary: `Could not read ${error.path}.`, detail: error.message }} />
  {/each}

  {#snippet reminderLine(next: { reminder: Reminder; atSeconds: number }, now: number)}
    {@const seconds = Math.ceil(next.atSeconds - now)}
    <div class="reminder" aria-live="polite">
      <span class="chip">Reminder</span>
      {next.reminder.text}
      <span class="muted">{seconds <= 0 ? "now" : `in ${seconds}s`}</span>
    </div>
  {/snippet}

  {#if !build}
    <p class="muted">No builds for {matchup ?? "this matchup"} yet. Make one on the Builds tab.</p>
    {#if upcomingReminder && clock !== null}
      <section class="panel next">{@render reminderLine(upcomingReminder, clock)}</section>
    {/if}
  {:else}
    {#if build.notes}<p class="muted">{build.notes}</p>{/if}
    {#if clock !== null}
      <!-- The one thing to read at a glance mid-game; stays in view while the list scrolls. -->
      <section class="panel next">
        {#if nextStep}
          <span class="heading">Next</span>
          <div class="next-step" aria-live="polite">{nextStep.text}</div>
          <div>
            <span class="next-in">in {Math.max(0, Math.ceil(nextStep.atSeconds - clock))}s</span>
            <span class="muted">at {gameTime(nextStep.atSeconds)}</span>
          </div>
          {#if stepAfterNext}
            <div class="muted">Then {stepAfterNext.text} at {gameTime(stepAfterNext.atSeconds)}</div>
          {/if}
        {:else}
          <div class="next-step">Build order done</div>
        {/if}
        {#if upcomingReminder}{@render reminderLine(upcomingReminder, clock)}{/if}
      </section>
    {/if}
    <ol class="panel" bind:this={list}>
      {#each build.steps as step, index (index)}
        <li class={stepClass(index, step.atSeconds)}>
          <span class="time">{gameTime(step.atSeconds)}</span>{step.text}
          {#if stepClass(index, step.atSeconds) === "soon"}<span class="chip soon-tag">soon</span>{/if}
        </li>
      {/each}
    </ol>
  {/if}
  {#if (build?.reminders.length ?? 0) + general.length > 0}
    <section class="panel reminder-list">
      <span class="heading">Reminders</span>
      <ul>
        {#each build?.reminders ?? [] as reminder, index (index)}
          <li><span class="schedule">{describeSchedule(reminder)}</span>{reminder.text}</li>
        {/each}
        {#each general as reminder, index (index)}
          <li>
            <span class="schedule">{describeSchedule(reminder)}</span>{reminder.text}
            <span class="muted">· every game</span>
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</section>

<style>
  section {
    margin-top: var(--space-4);
  }
  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .controls button {
    margin-left: auto;
  }
  .matchup {
    font-weight: 600;
  }
  .cue {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    margin-left: var(--space-3);
  }
  .cue input[type="number"] {
    width: 4em;
  }
  .cue input.invalid {
    border-color: var(--loss);
  }
  .next {
    position: sticky;
    top: 0;
    z-index: 1;
    margin-top: var(--space-3);
    padding: var(--space-3) var(--space-4) var(--space-3);
    background: var(--panel-solid);
  }
  .next .heading {
    margin: 0;
  }
  .next-step {
    font-size: 34px;
    font-weight: 600;
    line-height: 1.2;
  }
  .next-in {
    font-size: 24px;
    font-variant-numeric: tabular-nums;
    margin-right: var(--space-2);
  }
  /* The page scrolls, so the current step can be centred while the Next card stays on top. */
  ol {
    list-style: none;
    padding: var(--space-2) 0;
    margin: var(--space-2) 0;
  }
  li {
    padding: 4px 8px;
    border-left: 3px solid transparent;
  }
  .time {
    display: inline-block;
    width: 48px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .done {
    color: var(--muted);
  }
  .current {
    border-left-color: var(--accent);
    background: var(--panel);
  }
  .soon {
    color: var(--warn);
  }
  .reminder {
    margin-top: var(--space-2);
    font-size: 20px;
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
  }
  .reminder .chip {
    font-size: 12px;
    border-color: var(--accent);
  }
  .reminder-list {
    padding: var(--space-2) var(--space-3);
  }
  .reminder-list ul {
    list-style: none;
    padding: 0;
    margin: var(--space-1) 0 0;
  }
  .schedule {
    display: inline-block;
    min-width: 12em;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .soon-tag {
    margin-left: 8px;
    border-color: var(--warn);
  }
</style>
