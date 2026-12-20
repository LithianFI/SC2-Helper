<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import {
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
  import {
    draftProblem,
    effectiveUnit,
    emptyStep,
    normalizeName,
    splitCount,
    stepProblem,
    toDraft,
    toEdit,
    type BuildDraft,
  } from "./buildEdit";
  import { unitName } from "./format";
  import GeneralReminders from "./GeneralReminders.svelte";
  import Info from "./Info.svelte";
  import RemindersTable from "./RemindersTable.svelte";
  import { remindersProblem } from "./reminders";
  import { BUILD_MATCHUPS, matchupsFor } from "./matchups";
  import { knownMaps } from "./buildMaps";
  import { buildChoices } from "./buildProgress";
  import MapPicker from "./MapPicker.svelte";

  /** `playedMaps`: maps of own games, newest first, to assign builds to. */
  let { playedMaps }: { playedMaps: string[] } = $props();
  const ANY_MAP = "";

  /** Builds are for 1v1s, in `RACE_LETTERS` order. */
  const RACES = [
    { letter: "P", name: "Protoss" },
    { letter: "T", name: "Terran" },
    { letter: "Z", name: "Zerg" },
  ];
  const MATCHUPS = BUILD_MATCHUPS;
  const UNCHECKED_NOTE = "Not checked against replays: not a unit, structure or upgrade the checker knows";

  let view = $state<BuildsView | null>(null);
  let knownUnits = $state<string[]>([]);
  /** The build being edited: an existing id, or a new build's matchup. */
  let editing = $state<{ id: string | null; matchup: string } | null>(null);
  let draft = $state<BuildDraft | null>(null);
  /** The "Every game" reminders are open instead of a build. */
  let isShowingGeneral = $state(false);
  /** Which half of the build editor is shown. */
  let editorTab = $state<"steps" | "reminders">("steps");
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
  const groups = $derived(
    MATCHUPS.concat([...new Set((view?.builds ?? []).map((build) => build.matchup))].filter((m) => !MATCHUPS.includes(m)))
      .map((matchup) => ({ matchup, builds: buildChoices(view, matchup, mapFilter === ANY_MAP ? null : mapFilter) }))
      .filter((group) => group.builds.length > 0),
  );

  async function load(selectId: string | null = editing?.id ?? null) {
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

  function open(build: Build) {
    isShowingGeneral = false;
    editing = { id: build.id, matchup: build.matchup };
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
    setDraft({ name: "", notes: "", maps, steps: [emptyStep("0:20")], reminders: [] });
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

  function addStep() {
    if (draft === null) return;
    const last = draft.steps.at(-1);
    draft.steps.push(emptyStep(last?.time ?? "0:00"));
  }

  function duplicateStep(index: number) {
    draft?.steps.splice(index + 1, 0, { ...draft.steps[index] });
  }

  function removeStep(index: number) {
    draft?.steps.splice(index, 1);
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
      <select bind:value={newMatchup}>
        {#each RACES as race (race.letter)}
          <optgroup label={race.name}>
            {#each matchupsFor(race.letter) as matchup (matchup)}<option value={matchup}>{matchup}</option>{/each}
          </optgroup>
        {/each}
      </select>
      <button onclick={() => leaveDraft(startNew)}>New build</button>
    </div>
    <select bind:value={mapFilter} aria-label="Show builds for map">
      <option value={ANY_MAP}>All maps</option>
      {#each maps as map (map)}<option value={map}>{map}</option>{/each}
    </select>
    <h3 class="heading">Reminders</h3>
    <button class="list-item" class:active={isShowingGeneral} onclick={() => leaveDraft(showGeneral)}>
      In every game
    </button>
    {#each groups as group (group.matchup)}
      <h3 class="heading">{group.matchup}</h3>
      {#each group.builds as build (build.id)}
        <button
          class="list-item"
          class:active={editing?.id === build.id}
          onclick={() => leaveDraft(() => open(build))}
        >
          {build.name}
          {#if build.maps.length > 0}
            <span class="chip muted" title={build.maps.join(", ")}>{build.maps.length === 1 ? "1 map" : `${build.maps.length} maps`}</span>
          {/if}
          {#if view?.selected[build.matchup] === build.id}<span class="chip muted" title="Used on the Live tab">Live</span>{/if}
        </button>
      {/each}
    {/each}
    {#if view && view.errors.length > 0}
      <h3 class="heading warn">Can't be read</h3>
      {#each view.errors as fileError (fileError.path)}
        <p class="file-error"><code>{fileError.path}</code><br />{fileError.message}</p>
      {/each}
    {/if}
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
      <div class="panel fields">
        <div class="title">
          <span class="chip muted">{editing.matchup}</span>
          {#if editing.id}<code class="muted path">{editing.id}</code>{:else}<span class="muted">new build</span>{/if}
        </div>
        <label>Name <input bind:value={draft.name} /></label>
        <label>Notes <textarea rows="2" bind:value={draft.notes}></textarea></label>
        <div class="field-row">
          <span>Maps</span>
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
      </div>

      {#if editorTab === "steps"}
        <div class="panel" role="tabpanel" id="build-steps" aria-labelledby="build-steps-tab">
          <table class="data-table">
            <colgroup>
              <col class="time-column" />
              <col class="supply-column" />
              <col />
              <col class="say-column" />
              <col class="unit-column" />
              <col class="count-column" />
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
                <th>Text</th>
                <th><span class="nowrap">Say<Info label="Say" text="Spoken instead of the text, if set." /></span></th>
                <th>
                  <span class="nowrap">Unit<Info
                    label="Unit"
                    text="What the step is checked against in replays. Empty: taken from the text. ⚠ marks names the checker doesn't know."
                  /></span>
                </th>
                <th><span class="nowrap">Count<Info label="Count" text="Empty: from a ×N at the end of the text, else 1." align="end" /></span></th>
                <th></th>
              </tr>
            </thead>
            <tbody>
              {#each draft.steps as step, index (index)}
                {@const isChecked = knownNames.has(normalizeName(effectiveUnit(step)))}
                {@const isUnchecked = step.text.trim() !== "" && !isChecked}
                <tr class:invalid={stepProblem(step) !== null}>
                  <td><input bind:value={step.time} placeholder="m:ss" /></td>
                  <td><input bind:value={step.supply} inputmode="numeric" /></td>
                  <td><input bind:value={step.text} /></td>
                  <td><input bind:value={step.say} /></td>
                  <td class="unit-cell">
                    <!-- Marked rather than labelled, so rows keep one height. -->
                    <input
                      list="known-units"
                      bind:value={step.unit}
                      placeholder={splitCount(step.text)[0]}
                      class:unchecked={isUnchecked}
                      title={isUnchecked ? UNCHECKED_NOTE : ""}
                    />
                    {#if isUnchecked}<span class="flag warn unchecked-mark" aria-hidden="true">⚠&#xFE0E;</span>{/if}
                  </td>
                  <td><input bind:value={step.count} placeholder={String(splitCount(step.text)[1])} /></td>
                  <td class="row-actions">
                    <button class="icon" title="Duplicate step" aria-label="Duplicate step" onclick={() => duplicateStep(index)}>⧉</button>
                    <button class="icon" title="Remove step" aria-label="Remove step" onclick={() => removeStep(index)}>✕</button>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="add" onclick={addStep}>Add step</button>
        </div>
      {:else}
        <div class="panel reminders" role="tabpanel" id="build-reminders" aria-labelledby="build-reminders-tab">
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
          {#if view?.selected[editing.matchup] !== editing.id}
            <button onclick={useInLive} disabled={isDirty} title={isDirty ? "Save first" : ""}>Use in Live</button>
          {/if}
          {#if isConfirmingDelete}
            <span class="warn">Delete the file?</span>
            <button class="danger" onclick={remove}>Delete</button>
            <button onclick={() => (isConfirmingDelete = false)}>Cancel</button>
          {:else}
            <button onclick={() => (isConfirmingDelete = true)}>Delete…</button>
          {/if}
        {/if}
        {#if problem}<span class="error">{problem}</span>{:else if isDirty}<span class="muted">Unsaved changes</span>{/if}
      </div>
    {/if}
  </section>
</main>

{#snippet editorTabButton(target: "steps" | "reminders", label: string, count: number, hasProblem: boolean)}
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
    gap: 2px;
  }
  .new {
    display: flex;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .fields {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .title {
    display: flex;
    gap: var(--space-3);
    align-items: center;
  }
  label,
  .field-row {
    display: grid;
    grid-template-columns: 60px 1fr;
    align-items: center;
    gap: var(--space-2);
  }
  .panel:has(table) {
    padding: var(--space-2) var(--space-3);
  }
  th {
    padding: 4px;
  }
  /* Inputs already separate the rows. */
  td {
    padding: 2px 4px;
    border-bottom: none;
  }
  td input {
    width: 100%;
    box-sizing: border-box;
  }
  tr.invalid input {
    border-color: var(--loss);
  }
  .row-actions {
    white-space: nowrap;
  }
  input.unchecked {
    border-color: var(--warn);
    padding-right: 22px;
  }
  .unit-cell {
    position: relative;
  }
  .unchecked-mark {
    position: absolute;
    right: 11px;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
  }
  table {
    table-layout: fixed;
  }
  .time-column {
    width: 5.5em;
  }
  .supply-column {
    width: 5em;
  }
  .say-column {
    width: 22%;
  }
  .unit-column {
    width: 22%;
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
  .reminders {
    padding: var(--space-2) var(--space-3);
    display: flex;
    flex-direction: column;
  }
  .hint {
    font-size: 12px;
    margin-bottom: var(--space-2);
  }
  .path {
    font-size: 12px;
    margin-left: auto;
    overflow-wrap: anywhere;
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
  .confirm {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  .confirm {
    /* Sticky so a tab switch from a scrolled-down editor still shows the question. */
    position: sticky;
    top: calc(var(--header-height) + var(--space-2));
    z-index: 1;
    padding: var(--space-2) var(--space-3);
    background: var(--panel-solid);
  }
  .file-error {
    overflow-wrap: anywhere;
    font-size: 12px;
    color: var(--loss);
    margin: 2px 0;
  }
  .folder {
    font-size: 12px;
    margin-top: var(--space-3);
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
</style>
