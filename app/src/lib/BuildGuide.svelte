<script lang="ts">
  import { onMount } from "svelte";
  import {
    cueSettings,
    listBuilds,
    selectBuild,
    setCueSettings,
    type Build,
    type BuildsView,
    type CueSettings,
  } from "./api";
  import { gameTime } from "./format";

  /** `liveMatchup` and `clock` come from the running game; both null outside one. */
  let { liveMatchup, clock }: { liveMatchup: string | null; clock: number | null } = $props();

  /** Steps due within this many seconds are highlighted as coming up. */
  const SOON_SECONDS = 20;
  const MAX_LEAD_SECONDS = 30;

  let cues = $state<CueSettings | null>(null);

  let view = $state<BuildsView | null>(null);
  let loadError = $state<string | null>(null);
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

  async function load() {
    try {
      view = await listBuilds();
      loadError = null;
    } catch (error) {
      loadError = String(error);
    }
  }

  function pick(id: string) {
    if (!matchup) return;
    pickedIds[matchup] = id;
    selectBuild(matchup, id).catch((error) => (loadError = String(error)));
  }

  async function saveCues(isMuted: boolean, leadSeconds: number) {
    if (!Number.isFinite(leadSeconds) || leadSeconds < 0 || leadSeconds > MAX_LEAD_SECONDS) return;
    try {
      cues = await setCueSettings(isMuted, leadSeconds);
    } catch (error) {
      loadError = String(error);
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
    cueSettings().then((current) => (cues = current), (error) => (loadError = String(error)));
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
        Speak steps
      </label>
      <label class="cue" title="How many seconds before a step's time it is spoken">
        <input
          type="number"
          min="0"
          max={MAX_LEAD_SECONDS}
          value={cues.leadSeconds}
          onchange={(event) => saveCues(cues!.isMuted, event.currentTarget.valueAsNumber)}
        />
        s ahead
      </label>
    {/if}
    <button onclick={load} title="Read the build files again">Reload</button>
  </div>
  {#if cues?.speechError}<p class="error">{cues.speechError}</p>{/if}

  {#if loadError}<p class="error">{loadError}</p>{/if}
  {#each view?.errors ?? [] as error (error.path)}
    <p class="error">{error.path}: {error.message}</p>
  {/each}

  {#if !build}
    <p class="muted">
      No builds for {matchup ?? "this matchup"}. Add TOML files under
      <code>{view?.folder ?? "builds"}/{matchup ?? "PvZ"}/</code>.
    </p>
  {:else}
    {#if build.notes}<p class="muted">{build.notes}</p>{/if}
    {#if nextStep && clock !== null}
      <p class="next">
        Next in {Math.max(0, Math.ceil(nextStep.atSeconds - clock))}s: <strong>{nextStep.text}</strong>
      </p>
    {/if}
    <ol class="panel" bind:this={list}>
      {#each build.steps as step, index (index)}
        <li class={stepClass(index, step.atSeconds)}>
          <span class="time">{gameTime(step.atSeconds)}</span>{step.text}
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  section {
    margin-top: 16px;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 8px;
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
    gap: 4px;
    margin-left: 12px;
  }
  .cue input[type="number"] {
    width: 4em;
    font: inherit;
    color: inherit;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 4px;
    padding: 4px;
  }
  .next {
    font-size: 18px;
  }
  ol {
    list-style: none;
    padding: 6px 0;
    margin: 8px 0;
    max-height: calc(100vh - 340px);
    overflow-y: auto;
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
  .muted {
    color: var(--muted);
  }
  .error {
    color: var(--loss);
  }
</style>
