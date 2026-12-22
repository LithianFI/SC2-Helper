<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import {
    buildResults,
    createBuild,
    deleteBuild,
    knownBuildUnits,
    listBuilds,
    saveBuild,
    selectBuild,
    setUnsavedEdits,
    type Build,
    type BuildsView,
  } from "./api";
  import { draftProblem, emptyStep, isSpoken, normalizeName, stepProblem, toDraft, toEdit, type BuildDraft } from "./buildEdit";
  import { unitName } from "./format";
  import BuildRecord from "./BuildRecord.svelte";
  import BuildStepsTable from "./BuildStepsTable.svelte";
  import GeneralReminders from "./GeneralReminders.svelte";
  import RemindersTable from "./RemindersTable.svelte";
  import { remindersProblem } from "./reminders";
  import { BUILD_MATCHUPS, matchupsFor } from "./matchups";
  import { knownMaps } from "./buildMaps";
  import { buildChoices } from "./buildProgress";
  import MapPicker from "./MapPicker.svelte";

  type EditorTab = "steps" | "reminders" | "record";

  /** `playedMaps`: maps of own games, newest first, to assign builds to. `selectedId` and
   * `editorTab` are kept by App, so coming back from a game page shows the same build and tab. */
  let {
    playedMaps,
    selectedId = $bindable(null),
    editorTab = $bindable("steps"),
    onOpenGame,
  }: {
    playedMaps: string[];
    selectedId?: string | null;
    editorTab?: EditorTab;
    onOpenGame: (gameId: number) => void;
  } = $props();
  const ANY_MAP = "";

  /** Builds are for 1v1s, in `RACE_LETTERS` order. */
  const RACES = [
    { letter: "P", name: "Protoss" },
    { letter: "T", name: "Terran" },
    { letter: "Z", name: "Zerg" },
  ];
  const MATCHUPS = BUILD_MATCHUPS;

  let view = $state<BuildsView | null>(null);
  let knownUnits = $state<string[]>([]);
  /** The build being edited: an existing id, or a new build's matchup. */
  let editing = $state<{ id: string | null; matchup: string } | null>(null);
  let draft = $state<BuildDraft | null>(null);
  /** The "Every game" reminders are open instead of a build. */
  let isShowingGeneral = $state(false);
  /** Wins and losses by build id, for builds with games. */
  let results = $state<Record<string, { wins: number; losses: number }>>({});
  /** The draft as last loaded or saved, to tell whether there are changes. */
  let savedDraft = $state("");
  let pendingSwitch = $state<(() => void) | null>(null);
  let isConfirmingDelete = $state(false);
  let newMatchup = $state(MATCHUPS[0]);
  /** Lists only the builds for this map (and those for any map); `ANY_MAP` lists all. */
  let mapFilter = $state(ANY_MAP);
  let error = $state<Failure | null>(null);
  /** A confirmation such as "Saved."; it fades after a few seconds. */
  let message = $state<string | null>(null);

  const MESSAGE_MILLISECONDS = 4000;

  $effect(() => {
    if (message === null) return;
    const timer = setTimeout(() => (message = null), MESSAGE_MILLISECONDS);
    return () => clearTimeout(timer);
  });

  const knownNames = $derived(new Set(knownUnits.map(normalizeName)));
  const isDirty = $derived(draft !== null && JSON.stringify(draft) !== savedDraft);
  const problem = $derived(draft === null ? null : draftProblem(draft));
  const hasStepProblem = $derived(draft !== null && draft.steps.some((step) => stepProblem(step) !== null));
  const hasReminderProblem = $derived(draft !== null && remindersProblem(draft.reminders) !== null);
  const maps = $derived(knownMaps(view?.builds ?? [], playedMaps));
  const spokenCount = $derived(draft?.steps.filter((step) => isSpoken(step, draft!.speakUntil)).length ?? 0);
  const isLiveBuild = $derived(editing?.id != null && view?.selected[editing.matchup] === editing.id);
  const groups = $derived(
    MATCHUPS.concat([...new Set((view?.builds ?? []).map((build) => build.matchup))].filter((m) => !MATCHUPS.includes(m)))
      .map((matchup) => ({ matchup, builds: buildChoices(view, matchup, mapFilter === ANY_MAP ? null : mapFilter) }))
      .filter((group) => group.builds.length > 0),
  );

  async function load(selectId: string | null = editing?.id ?? selectedId) {
    loadResults();
    try {
      view = await listBuilds();
      error = null;
    } catch (failure) {
      error = describeFailure("Could not read the build files.", failure);
      return;
    }
    if (isShowingGeneral) return;
    const build = view.builds.find((candidate) => candidate.id === selectId) ?? view.builds[0];
    if (build) open(build);
  }

  function loadResults() {
    buildResults().then(
      (loaded) => (results = loaded),
      (failure) => (error = describeFailure("Could not count the games with each build.", failure)),
    );
  }

  function open(build: Build) {
    isShowingGeneral = false;
    editing = { id: build.id, matchup: build.matchup };
    selectedId = build.id;
    setDraft(toDraft(build));
  }

  function showGeneral() {
    isShowingGeneral = true;
    editing = null;
    draft = null;
    message = null;
  }

  function setDraft(next: BuildDraft) {
    draft = next;
    savedDraft = JSON.stringify(next);
    isConfirmingDelete = false;
  }

  /** Runs `change` now, or after the user agrees to drop unsaved edits. Also used by App for tab switches. */
  export function leaveDraft(change: () => void) {
    if (isDirty) pendingSwitch = change;
    else change();
  }

  function startNew() {
    isShowingGeneral = false;
    editorTab = "steps";
    editing = { id: null, matchup: newMatchup };
    const maps = mapFilter === ANY_MAP ? [] : [mapFilter];
    setDraft({ name: "", notes: "", maps, speakUntil: "", steps: [emptyStep("0:20")], reminders: [] });
    message = null;
  }

  async function save() {
    if (draft === null || editing === null || problem !== null) return;
    try {
      if (editing.id === null) {
        const id = await createBuild(editing.matchup, toEdit(draft));
        message = `Created ${id}.`;
        await load(id);
      } else {
        await saveBuild(editing.id, toEdit(draft));
        message = "Saved.";
        await load(editing.id);
      }
      error = null;
    } catch (failure) {
      error = describeFailure("Could not save the build.", failure);
    }
  }

  async function saveCopy() {
    if (draft === null || editing === null || problem !== null) return;
    try {
      const id = await createBuild(editing.matchup, toEdit({ ...draft, name: `${draft.name} (copy)` }));
      message = `Saved a copy as ${id}.`;
      await load(id);
    } catch (failure) {
      error = describeFailure("Could not save a copy.", failure);
    }
  }

  async function remove() {
    if (editing?.id == null) return;
    try {
      await deleteBuild(editing.id);
      message = `Deleted ${editing.id}.`;
      editing = null;
      draft = null;
      await load(null);
    } catch (failure) {
      error = describeFailure("Could not delete the build.", failure);
    }
  }

  async function useInLive() {
    if (editing?.id == null) return;
    try {
      await selectBuild(editing.matchup, editing.id);
      await load(editing.id);
    } catch (failure) {
      error = describeFailure("Could not choose the build for Live.", failure);
    }
  }

  // Closing the window asks first while this is true; leaving the page drops the edits.
  $effect(() => {
    const report = (failure: unknown) =>
      (error = describeFailure("Could not tell the app about unsaved changes; closing the window won't ask.", failure));
    setUnsavedEdits(isDirty).catch(report);
    return () => setUnsavedEdits(false).catch(report);
  });

  onMount(() => {
    knownBuildUnits().then(
      (units) => (knownUnits = units),
      (failure) => (error = describeFailure("Could not load the unit names.", failure)),
    );
    load();
  });
</script>

<main>
  <aside class="panel">
    <div class="new">
      <select bind:value={newMatchup} aria-label="Matchup of the new build">
        {#each RACES as race (race.letter)}
          <optgroup label={race.name}>
            {#each matchupsFor(race.letter) as matchup (matchup)}<option value={matchup}>{matchup}</option>{/each}
          </optgroup>
        {/each}
      </select>
      <button class="new-button" onclick={() => leaveDraft(startNew)}>New build</button>
    </div>
    <select bind:value={mapFilter} aria-label="Show builds for map">
      <option value={ANY_MAP}>All maps</option>
      {#each maps as map (map)}<option value={map}>{map}</option>{/each}
    </select>
    <div class="list">
      <h3 class="heading">Reminders</h3>
      <button class="list-item" class:active={isShowingGeneral} onclick={() => leaveDraft(showGeneral)}>
        In every game
      </button>
      {#each groups as group (group.matchup)}
        <h3 class="heading">{group.matchup}</h3>
        {#each group.builds as build (build.id)}
          <button
            class="list-item build-item"
            class:active={editing?.id === build.id}
            onclick={() => leaveDraft(() => open(build))}
          >
            <span class="name">{build.name}</span>
            {#if results[build.id]}
              {@const result = results[build.id]}
              <span class="steps" title="Your wins and losses with it">
                <span class="win">{result.wins}</span>–<span class="loss">{result.losses}</span>
              </span>
            {:else}
              <span class="muted steps" title="Steps">{build.steps.length}</span>
            {/if}
            {#if build.maps.length > 0 || view?.selected[build.matchup] === build.id}
              <span class="chips">
                {#if view?.selected[build.matchup] === build.id}<span class="chip live" title="Used on the Live tab">Live</span>{/if}
                {#if build.maps.length > 0}
                  <span class="chip muted" title={build.maps.join(", ")}>{build.maps.length === 1 ? build.maps[0] : `${build.maps.length} maps`}</span>
                {/if}
              </span>
            {/if}
          </button>
        {/each}
      {/each}
    </div>
    {#if view}<p class="muted folder">Files: <code>{view.folder}</code></p>{/if}
  </aside>

  <section class="editor">
    {#if pendingSwitch}
      <div class="panel confirm">
        Unsaved changes.
        <button
          class="danger"
          onclick={() => {
            const change = pendingSwitch;
            pendingSwitch = null;
            change?.();
          }}>Discard them</button
        >
        <button onclick={() => (pendingSwitch = null)}>Keep editing</button>
      </div>
    {/if}
    {#if error}<ErrorNote failure={error} />{/if}
    {#each view?.errors ?? [] as fileError (fileError.path)}
      <ErrorNote failure={{ summary: `Could not read ${fileError.path}.`, detail: fileError.message }} />
    {/each}
    <!-- Always present, so screen readers announce what appears in it. -->
    <div role="status">{#if message}<p class="muted" transition:fade>{message}</p>{/if}</div>

    {#if isShowingGeneral}
      <GeneralReminders />
    {:else if draft === null || editing === null}
      <p class="muted">
        No builds yet. Make one with "New build", or "Save as build…" on a game page. Reminders work without a build:
        <button class="link" onclick={showGeneral}>reminders in every game</button>.
      </p>
    {:else}
      <div class="panel card">
        <div class="title-row">
          <input class="quiet title" bind:value={draft.name} placeholder="Name the build" aria-label="Build name" />
          {#if isLiveBuild}<span class="chip live" title="Live follows this build in {editing.matchup}">Live</span>{/if}
        </div>
        <p class="muted meta">
          <span class="chip">{editing.matchup}</span>
          {draft.steps.length} {draft.steps.length === 1 ? "step" : "steps"} · {spokenCount} spoken
          {#if draft.reminders.length > 0}· {draft.reminders.length} {draft.reminders.length === 1 ? "reminder" : "reminders"}{/if}
          ·
          {#if editing.id}<span class="file" title="File in the builds folder">{editing.id}</span>{:else}new build, not saved yet{/if}
        </p>
        <textarea
          class="quiet notes"
          rows="2"
          bind:value={draft.notes}
          placeholder="Notes: the plan in a sentence, what to look out for"
          aria-label="Notes"
        ></textarea>
        <div class="maps">
          <span class="muted">Maps</span>
          <MapPicker bind:maps={draft.maps} knownMaps={maps} />
        </div>
      </div>

      <!-- Readable names as values: WebKitGTK shows only the value, and the checker ignores spaces and case. -->
      <datalist id="known-units">
        {#each knownUnits as unit (unit)}<option value={unitName(unit)}></option>{/each}
      </datalist>

      <div class="tab-strip editor-tabs" role="tablist">
        {@render editorTabButton("steps", "Steps", draft.steps.length, hasStepProblem)}
        {@render editorTabButton("reminders", "Reminders", draft.reminders.length, hasReminderProblem)}
        {#if editing.id !== null}
          {@const result = results[editing.id]}
          {@render editorTabButton("record", "Record", result ? result.wins + result.losses : 0, false)}
        {/if}
      </div>

      {#if editorTab === "steps"}
        <div class="panel tab-panel" role="tabpanel" id="build-steps" aria-labelledby="build-steps-tab">
          <BuildStepsTable bind:steps={draft.steps} bind:speakUntil={draft.speakUntil} {knownNames} />
        </div>
      {:else if editorTab === "record" && editing.id !== null}
        {@const buildId = editing.id}
        <div class="panel tab-panel" role="tabpanel" id="build-record" aria-labelledby="build-record-tab">
          <BuildRecord {buildId} {isDirty} onOpenGame={(gameId) => leaveDraft(() => onOpenGame(gameId))} />
        </div>
      {:else}
        <div class="panel tab-panel reminders" role="tabpanel" id="build-reminders" aria-labelledby="build-reminders-tab">
          <p class="muted hint">
            Spoken at their time while this build runs, e.g. "Scout" at 3:30; not checked against replays. For reminders
            in every game, with or without a build, see
            <button class="link" onclick={() => leaveDraft(showGeneral)}>In every game</button>.
          </p>
          <RemindersTable bind:reminders={draft.reminders} />
        </div>
      {/if}

      <div class="actions panel">
        <button class="primary" onclick={save} disabled={problem !== null || (editing.id !== null && !isDirty)}>
          {editing.id === null ? "Create build" : "Save"}
        </button>
        {#if editing.id !== null}
          <button onclick={saveCopy} disabled={problem !== null}>Save as copy</button>
          {#if !isLiveBuild}
            <button onclick={useInLive} disabled={isDirty} title={isDirty ? "Save first" : ""}>Use in Live</button>
          {/if}
        {/if}
        {#if problem}<span class="error">{problem}</span>{:else if isDirty}<span class="muted">Unsaved changes</span>{/if}
        {#if editing.id !== null}
          <span class="delete">
            {#if isConfirmingDelete}
              <span class="warn">Delete the file?</span>
              <button class="danger" onclick={remove}>Delete</button>
              <button onclick={() => (isConfirmingDelete = false)}>Cancel</button>
            {:else}
              <button onclick={() => (isConfirmingDelete = true)}>Delete…</button>
            {/if}
          </span>
        {/if}
      </div>
    {/if}
  </section>
</main>

{#snippet editorTabButton(target: EditorTab, label: string, count: number, hasProblem: boolean)}
  <button
    role="tab"
    id="build-{target}-tab"
    aria-controls="build-{target}"
    aria-selected={editorTab === target}
    class:active={editorTab === target}
    onclick={() => (editorTab = target)}
  >
    {label} <span class="count">{count}</span>
    {#if hasProblem}<span class="error" title="Has a problem">●</span>{/if}
  </button>
{/snippet}

<style>
  main {
    padding: var(--space-3) var(--space-4);
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
  }
  aside {
    padding: var(--space-2) var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    /* The list scrolls inside the window instead of stretching the page, as on Opponents. */
    position: sticky;
    top: calc(var(--header-height) + var(--space-2));
    max-height: calc(100vh - var(--header-height) - 2 * var(--space-2));
    box-sizing: border-box;
  }
  .new {
    display: flex;
    gap: var(--space-2);
  }
  .new-button {
    flex: 1;
  }
  .list {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .list .heading {
    margin: var(--space-2) 0 var(--space-1);
  }
  .build-item {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px var(--space-2);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .steps {
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .chips {
    grid-column: 1 / -1;
    overflow: hidden;
    white-space: nowrap;
  }
  .chips .chip {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    vertical-align: bottom;
  }
  .chip.live {
    border-color: var(--accent);
    color: var(--accent);
  }
  .folder {
    font-size: 12px;
    margin-top: auto;
    padding-top: var(--space-2);
    overflow-wrap: anywhere;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }
  .card {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .title-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  /* The name as the page's title, as on Opponents, but editable in place. */
  .title {
    flex: 1;
    min-width: 0;
    font-size: 18px;
    font-weight: 500;
    padding: 2px 4px;
    margin-left: -4px;
  }
  .meta {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .meta .chip {
    margin-right: 0;
  }
  .file {
    font-family: ui-monospace, monospace;
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .notes {
    padding: 4px;
    margin-left: -4px;
  }
  .maps {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .tab-panel {
    padding: var(--space-3) var(--space-4);
  }
  .reminders {
    display: flex;
    flex-direction: column;
  }
  .hint {
    font-size: 12px;
    margin-bottom: var(--space-2);
  }
  /* Underlined tabs rather than boxes, so they read as views of one build, not actions. */
  .editor-tabs {
    margin-bottom: calc(-1 * var(--space-2));
  }
  .count {
    color: var(--muted);
    font-size: 12px;
  }
  /* Stays in view at the bottom while scrolling a long build. */
  .actions {
    position: sticky;
    bottom: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background: var(--panel-solid);
  }
  .actions,
  .confirm,
  .delete {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  /* Away from Save, so a destructive click is never a slip. */
  .delete {
    margin-left: auto;
  }
  .confirm {
    /* Sticky so a tab switch from a scrolled-down editor still shows the question. */
    position: sticky;
    top: calc(var(--header-height) + var(--space-2));
    z-index: 1;
    padding: var(--space-2) var(--space-3);
    background: var(--panel-solid);
  }
  p {
    margin: 0;
  }
</style>
