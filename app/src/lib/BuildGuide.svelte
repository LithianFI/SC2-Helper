<script lang="ts">
  import { onMount } from "svelte";
  import {
    cueSettings,
    onCueSettingsChanged,
    generalReminders,
    listBuilds,
    liveBuildOptions,
    selectBuild,
    setCueSettings,
    setCueVoice,
    testCueVoice,
    setLiveBuildOptions,
    type BuildsView,
    type CueSettings,
    type LiveAlign,
    type LiveBuildOptions,
    type Reminder,
  } from "./api";
  import { knownMaps } from "./buildMaps";
  import { isOneVsOne } from "./filters";
  import { describeSchedule } from "./reminders";
  import {
    SOON_SECONDS,
    buildChoices,
    chooseBuild,
    currentStepIndex,
    upcomingReminder as reminderAt,
  } from "./buildProgress";
  import { gameTime, stepWhen } from "./format";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { sortedVoices, voiceLabel } from "./voices";

  /** `liveMatchup`, `clock` and `liveBuild` come from the running game; null outside one (`liveBuild`
   * is the build the cues follow). `align` is the Live tab's layout, chosen here with the other Live
   * options (the page arranges itself by it). `playedMaps`: maps of own games, newest first.
   * `shownMatchup` reports the matchup on screen, for the overlay's preview. `lastMatchup`: the latest
   * own game's matchup, shown outside a game (even without builds) rather than another race's build. */
  let {
    liveMatchup,
    clock,
    liveBuild,
    playedMaps,
    align,
    onAlignChange,
    shownMatchup = $bindable(null),
    lastMatchup,
  }: {
    liveMatchup: string | null;
    clock: number | null;
    liveBuild: { id: string | null; isDrawn: boolean } | null;
    playedMaps: string[];
    align: LiveAlign;
    onAlignChange: (next: LiveAlign) => void;
    shownMatchup?: string | null;
    lastMatchup: string | null;
  } = $props();

  const MAX_LEAD_SECONDS = 30;

  let cues = $state<CueSettings | null>(null);
  let buildOptions = $state<LiveBuildOptions>({ map: null, isRoulette: false });

  let view = $state<BuildsView | null>(null);
  let general = $state<Reminder[]>([]);
  let loadError = $state<Failure | null>(null);
  let previewMatchup = $state<string | null>(null);
  let pickedIds = $state<Record<string, string>>({});
  let list = $state<HTMLOListElement | null>(null);

  const ownMatchup = $derived(lastMatchup !== null && isOneVsOne(lastMatchup) ? lastMatchup : null);
  const matchups = $derived(
    [...new Set([...(view?.builds.map((build) => build.matchup) ?? []), ...(ownMatchup ? [ownMatchup] : [])])].sort(),
  );
  const matchup = $derived(liveMatchup ?? previewMatchup ?? ownMatchup ?? matchups[0] ?? null);
  // The chosen map stays listed even if no game or build names it any more.
  const maps = $derived(knownMaps(view?.builds ?? [], [...playedMaps, ...(buildOptions.map ? [buildOptions.map] : [])]));
  const choices = $derived(buildChoices(view, matchup, buildOptions.map));
  const build = $derived(
    chooseBuild(view, matchup, buildOptions.map, {
      liveId: liveMatchup ? liveBuild?.id : null,
      pickedId: matchup ? pickedIds[matchup] : undefined,
    }),
  );
  /** In a game, a roulette build is the game's: there is nothing to pick. */
  const isDrawn = $derived(liveMatchup !== null && (liveBuild?.isDrawn ?? false));
  const currentIndex = $derived(currentStepIndex(build, clock));
  const nextStep = $derived(build?.steps[currentIndex + 1] ?? null);
  const upcomingReminder = $derived(reminderAt([...(build?.reminders ?? []), ...general], clock));
  const stepAfterNext = $derived(build?.steps[currentIndex + 2] ?? null);
  /** Builds without supplies get no empty column. */
  const hasSupply = $derived(build?.steps.some((step) => step.supply !== null) ?? false);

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

  async function saveBuildOptions(next: LiveBuildOptions) {
    buildOptions = next;
    try {
      await setLiveBuildOptions(next);
    } catch (error) {
      loadError = describeFailure("Could not save the map and roulette choice.", error);
    }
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

  async function saveVoice(voice: string | null) {
    try {
      cues = await setCueVoice(voice);
    } catch (error) {
      loadError = describeFailure("Could not save the voice.", error);
    }
  }

  function testVoice() {
    testCueVoice().catch((error) => (loadError = describeFailure("Could not test the voice.", error)));
  }

  const voices = $derived(cues ? sortedVoices(cues.voices, navigator.language) : []);

  function stepClass(index: number, atSeconds: number): string {
    if (clock === null) return "";
    if (index < currentIndex) return "done";
    if (index === currentIndex) return "current";
    return atSeconds - clock <= SOON_SECONDS ? "soon" : "";
  }

  $effect(() => {
    shownMatchup = matchup;
  });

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
    liveBuildOptions().then(
      (current) => (buildOptions = current),
      (error) => (loadError = describeFailure("Could not load the map and roulette choice.", error)),
    );
    // The voice note is known only once the poller has applied the voice.
    const unlisten = onCueSettingsChanged((current) => (cues = current));
    return () => {
      unlisten.then((stop) => stop());
    };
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
    {#if isDrawn && build}
      <span>{build.name}</span>
      <span class="chip" title="Drawn at random for this game">Roulette</span>
    {:else if choices.length > 0}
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
  <div class="controls">
    <label class="cue first" title="The game doesn't tell which map it is on: choose it to see the builds for it first">
      Map
      <select
        value={buildOptions.map ?? ""}
        onchange={(event) => saveBuildOptions({ ...buildOptions, map: event.currentTarget.value || null })}
      >
        <option value="">Any map</option>
        {#each maps as map (map)}<option value={map}>{map}</option>{/each}
      </select>
    </label>
    <label class="cue" title="Each game starts with a random build for its matchup (and map, if chosen)">
      <input
        type="checkbox"
        checked={buildOptions.isRoulette}
        onchange={(event) => saveBuildOptions({ ...buildOptions, isRoulette: event.currentTarget.checked })}
      />
      Build order roulette
    </label>
    {#if buildOptions.isRoulette && !isDrawn}
      <span class="muted">A random build is drawn when a game starts.</span>
    {/if}
    {#if cues && !cues.speechError}
      <label class="cue" title="The voice cues and reminders are spoken in">
        Voice
        <select value={cues.voice ?? ""} onchange={(event) => saveVoice(event.currentTarget.value || null)}>
          <option value="">System default</option>
          {#each voices as voice (voice.id)}<option value={voice.id}>{voiceLabel(voice)}</option>{/each}
          {#if cues.voice && !cues.voices.some((voice) => voice.id === cues!.voice)}
            <option value={cues.voice}>Not installed (the default speaks)</option>
          {/if}
        </select>
      </label>
      <button onclick={testVoice} title="Says a sample cue, even when muted">Test</button>
    {/if}
  </div>
  {#if cues?.voiceNote}<p class="muted">{cues.voiceNote}</p>{/if}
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
            <span class="muted">at {stepWhen(nextStep.atSeconds, nextStep.supply)}</span>
          </div>
          {#if stepAfterNext}
            <div class="muted">Then {stepAfterNext.text} at {stepWhen(stepAfterNext.atSeconds, stepAfterNext.supply)}</div>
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
          <span class="time">{gameTime(step.atSeconds)}</span>{#if hasSupply}<span class="supply"
              >{step.supply ?? ""}</span
            >{/if}{step.text}
          {#if stepClass(index, step.atSeconds) === "soon"}<span class="chip soon-tag">soon</span>{/if}
        </li>
      {/each}
    </ol>
  {/if}
  {#if (build?.reminders.length ?? 0) + general.length === 0 && view !== null}
    <p class="muted">No reminders. Add some on the Builds tab, for this build or for every game.</p>
  {:else if (build?.reminders.length ?? 0) + general.length > 0}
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
  .cue.first {
    margin-left: 0;
  }
  .cue input[type="number"] {
    width: 4em;
  }
  .cue input.invalid {
    border-color: var(--loss);
  }
  .next {
    position: sticky;
    top: var(--header-height);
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
  .supply {
    display: inline-block;
    width: 32px;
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
