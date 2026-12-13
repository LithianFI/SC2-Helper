<script lang="ts">
  import { onMount } from "svelte";
  import {
    createBuild,
    deleteBuild,
    knownBuildUnits,
    listBuilds,
    saveBuild,
    selectBuild,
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

  const MATCHUPS = ["PvZ", "PvT", "PvP", "PvR"];

  let view = $state<BuildsView | null>(null);
  let knownUnits = $state<string[]>([]);
  /** The build being edited: an existing id, or a new build's matchup. */
  let editing = $state<{ id: string | null; matchup: string } | null>(null);
  let draft = $state<BuildDraft | null>(null);
  /** The draft as last loaded or saved, to tell whether there are changes. */
  let savedDraft = $state("");
  let pendingSwitch = $state<(() => void) | null>(null);
  let isConfirmingDelete = $state(false);
  let newMatchup = $state(MATCHUPS[0]);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);

  const knownNames = $derived(new Set(knownUnits.map(normalizeName)));
  const isDirty = $derived(draft !== null && JSON.stringify(draft) !== savedDraft);
  const problem = $derived(draft === null ? null : draftProblem(draft));
  const groups = $derived(
    MATCHUPS.concat([...new Set((view?.builds ?? []).map((build) => build.matchup))].filter((m) => !MATCHUPS.includes(m)))
      .map((matchup) => ({ matchup, builds: (view?.builds ?? []).filter((build) => build.matchup === matchup) }))
      .filter((group) => group.builds.length > 0),
  );

  async function load(selectId: string | null = editing?.id ?? null) {
    try {
      view = await listBuilds();
      error = null;
    } catch (failure) {
      error = String(failure);
      return;
    }
    const build = view.builds.find((candidate) => candidate.id === selectId) ?? view.builds[0];
    if (build) open(build);
  }

  function open(build: Build) {
    editing = { id: build.id, matchup: build.matchup };
    setDraft(toDraft(build));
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
    editing = { id: null, matchup: newMatchup };
    setDraft({ name: "", notes: "", steps: [emptyStep("0:20")] });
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
      error = String(failure);
    }
  }

  async function saveCopy() {
    if (draft === null || editing === null || problem !== null) return;
    try {
      const id = await createBuild(editing.matchup, toEdit({ ...draft, name: `${draft.name} (copy)` }));
      message = `Saved a copy as ${id}.`;
      await load(id);
    } catch (failure) {
      error = String(failure);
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
      error = String(failure);
    }
  }

  async function useInLive() {
    if (editing?.id == null) return;
    try {
      await selectBuild(editing.matchup, editing.id);
      await load(editing.id);
    } catch (failure) {
      error = String(failure);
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

  onMount(() => {
    knownBuildUnits().then((units) => (knownUnits = units), (failure) => (error = String(failure)));
    load();
  });
</script>

<main>
  <aside class="panel">
    <div class="new">
      <select bind:value={newMatchup}>
        {#each MATCHUPS as matchup (matchup)}<option value={matchup}>{matchup}</option>{/each}
      </select>
      <button onclick={() => leaveDraft(startNew)}>New build</button>
    </div>
    {#each groups as group (group.matchup)}
      <h3 class="heading">{group.matchup}</h3>
      {#each group.builds as build (build.id)}
        <button
          class="build"
          class:active={editing?.id === build.id}
          onclick={() => leaveDraft(() => open(build))}
        >
          {build.name}
          {#if view?.selected[build.matchup] === build.id}<span class="tag" title="Used on the Live tab">Live</span>{/if}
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
          onclick={() => {
            const change = pendingSwitch;
            pendingSwitch = null;
            change?.();
          }}>Discard them</button
        >
        <button onclick={() => (pendingSwitch = null)}>Keep editing</button>
      </div>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}
    {#if message}<p class="muted">{message}</p>{/if}

    {#if draft === null || editing === null}
      <p class="muted">No builds yet. Make one with "New build", or "Save as build…" on a game page.</p>
    {:else}
      <div class="panel fields">
        <div class="title">
          <span class="tag">{editing.matchup}</span>
          {#if editing.id}<code class="muted">{editing.id}</code>{:else}<span class="muted">new build</span>{/if}
        </div>
        <label>Name <input bind:value={draft.name} /></label>
        <label>Notes <textarea rows="2" bind:value={draft.notes}></textarea></label>
      </div>

      <datalist id="known-units">
        {#each knownUnits as unit (unit)}<option value={unit}>{unitName(unit)}</option>{/each}
      </datalist>

      <div class="panel">
        <table>
          <colgroup>
            <col class="time-column" />
            <col />
            <col class="say-column" />
            <col class="unit-column" />
            <col class="count-column" />
            <col class="actions-column" />
          </colgroup>
          <thead>
            <tr>
              <th>Time</th>
              <th>Text</th>
              <th title="Spoken instead of the text, if set">Say</th>
              <th title="What the step is checked against in replays; empty: taken from the text">Unit</th>
              <th title="Empty: from a ×N at the end of the text, else 1">Count</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each draft.steps as step, index (index)}
              {@const isChecked = knownNames.has(normalizeName(effectiveUnit(step)))}
              <tr class:invalid={stepProblem(step) !== null}>
                <td><input bind:value={step.time} placeholder="m:ss" /></td>
                <td><input bind:value={step.text} /></td>
                <td><input bind:value={step.say} /></td>
                <td>
                  <!-- Marked rather than labelled, so rows keep one height. -->
                  <input
                    list="known-units"
                    bind:value={step.unit}
                    placeholder={splitCount(step.text)[0]}
                    class:unchecked={step.text.trim() !== "" && !isChecked}
                    title={step.text.trim() !== "" && !isChecked
                      ? "Not checked against replays: not a unit, structure or upgrade the checker knows"
                      : ""}
                  />
                </td>
                <td><input bind:value={step.count} placeholder={String(splitCount(step.text)[1])} /></td>
                <td class="row-actions">
                  <button title="Duplicate" onclick={() => duplicateStep(index)}>⧉</button>
                  <button title="Remove" onclick={() => removeStep(index)}>✕</button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        <button class="add" onclick={addStep}>Add step</button>
      </div>

      <div class="actions panel">
        <button onclick={save} disabled={problem !== null || (editing.id !== null && !isDirty)}>
          {editing.id === null ? "Create build" : "Save"}
        </button>
        {#if editing.id !== null}
          <button onclick={saveCopy} disabled={problem !== null}>Save as copy</button>
          {#if view?.selected[editing.matchup] !== editing.id}
            <button onclick={useInLive} disabled={isDirty} title={isDirty ? "Save first" : ""}>Use in Live</button>
          {/if}
          {#if isConfirmingDelete}
            <span class="warn">Delete the file?</span>
            <button onclick={remove}>Delete</button>
            <button onclick={() => (isConfirmingDelete = false)}>Cancel</button>
          {:else}
            <button onclick={() => (isConfirmingDelete = true)}>Delete…</button>
          {/if}
        {/if}
        {#if problem}<span class="error">{problem}</span>{:else if isDirty}<span class="muted">Unsaved changes</span>{/if}
      </div>
      <p class="muted">Steps are sorted by time when saved.</p>
    {/if}
  </section>
</main>

<style>
  main {
    padding: 12px 16px;
    display: grid;
    grid-template-columns: 260px minmax(0, 1fr);
    gap: 16px;
    align-items: start;
  }
  aside {
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .new {
    display: flex;
    gap: 6px;
    margin-bottom: 6px;
  }
  .build {
    text-align: left;
    border-color: transparent;
    background: transparent;
  }
  .build.active {
    border-color: var(--accent);
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .fields {
    padding: 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .title {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  label {
    display: grid;
    grid-template-columns: 60px 1fr;
    align-items: center;
    gap: 8px;
  }
  .panel:has(table) {
    padding: 8px 12px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th {
    text-align: left;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 4px;
  }
  td {
    padding: 2px 4px;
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
  }
  table {
    table-layout: fixed;
  }
  .time-column {
    width: 5.5em;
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
    margin-top: 6px;
  }
  /* Stays in view at the bottom while scrolling a long build. */
  .actions {
    position: sticky;
    bottom: 8px;
    padding: 8px 12px;
    background: var(--panel-solid);
  }
  .actions,
  .confirm {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .confirm {
    /* Sticky so a tab switch from a scrolled-down editor still shows the question. */
    position: sticky;
    top: 8px;
    z-index: 1;
    padding: 8px 12px;
    background: var(--panel-solid);
  }
  .tag {
    font-size: 12px;
    color: var(--muted);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 0 4px;
    margin-left: 6px;
  }
  .file-error {
    overflow-wrap: anywhere;
    font-size: 12px;
    color: var(--loss);
    margin: 2px 0;
  }
  .folder {
    font-size: 12px;
    margin-top: 10px;
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--muted);
  }
  .warn {
    color: var(--warn);
  }
  .error {
    color: var(--loss);
  }
  p {
    margin: 0;
  }
</style>
