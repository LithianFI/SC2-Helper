<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { opponentLabelsInUse, setOpponentLabels, setOpponentNote, type OpponentRow } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** Edits one opponent's note and labels; `onChange` gets the saved values. */
  let {
    opponent,
    onChange = () => {},
  }: { opponent: OpponentRow; onChange?: (note: string, labels: string[]) => void } = $props();

  // Copies taken once: the parent keys this component by opponent, and its row may not
  // follow saves (the game page's does not).
  let savedNote = $state(untrack(() => opponent.note));
  let note = $state(untrack(() => opponent.note));
  let labels = $state(untrack(() => [...opponent.labels]));
  let newLabel = $state("");
  // Unique per opponent: a team game's page shows several of these.
  const suggestionListId = untrack(() => `opponent-labels-${opponent.toon}`);
  let suggestions = $state<string[]>([]);
  let error = $state<Failure | null>(null);

  const isNoteChanged = $derived(note.trim() !== savedNote);
  const unusedSuggestions = $derived(
    suggestions.filter((label) => !labels.some((own) => own.toLowerCase() === label.toLowerCase())),
  );

  onMount(() => {
    opponentLabelsInUse().then(
      (loaded) => (suggestions = loaded),
      (failure) => (error = describeFailure("Could not load label suggestions.", failure)),
    );
  });

  async function saveNote() {
    try {
      await setOpponentNote(opponent.toon, note);
      note = note.trim();
      savedNote = note;
      error = null;
      onChange(note, labels);
    } catch (failure) {
      error = describeFailure("Could not save the note.", failure);
    }
  }

  async function saveLabels(next: string[]) {
    try {
      await setOpponentLabels(opponent.toon, next);
      labels = next;
      error = null;
      onChange(savedNote, next);
    } catch (failure) {
      error = describeFailure("Could not save the labels.", failure);
    }
  }

  function addLabel() {
    const label = newLabel.trim();
    if (!label) return;
    newLabel = "";
    if (labels.some((own) => own.toLowerCase() === label.toLowerCase())) return;
    saveLabels([...labels, label]);
  }

  function addOnEnter(event: KeyboardEvent) {
    if (event.key === "Enter") addLabel();
  }
</script>

<div class="notes">
  <div class="labels">
    {#each labels as label (label)}
      <span class="label">
        {label}
        <button class="remove" title="Remove label {label}" aria-label="Remove label {label}" onclick={() => saveLabels(labels.filter((own) => own !== label))}
          >×</button
        >
      </span>
    {/each}
    <input
      class="new-label"
      list={suggestionListId}
      placeholder="Add label, e.g. cheeser"
      bind:value={newLabel}
      onkeydown={addOnEnter}
    />
    <button onclick={addLabel} disabled={!newLabel.trim()}>Add</button>
    <datalist id={suggestionListId}>
      {#each unusedSuggestions as label (label)}<option value={label}></option>{/each}
    </datalist>
  </div>
  <textarea rows="2" placeholder="Notes about this player" bind:value={note}></textarea>
  <div class="actions">
    <button class="primary" onclick={saveNote} disabled={!isNoteChanged}>Save note</button>
    {#if isNoteChanged}<span class="muted">Unsaved note</span>{/if}
  </div>
  {#if error}<ErrorNote failure={error} />{/if}
</div>

<style>
  .notes {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .labels {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }
  .label {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    font-size: 12px;
    border: 1px solid var(--warn);
    border-radius: 3px;
    padding: 0 0 0 5px;
  }
  .remove {
    border: none;
    background: transparent;
    padding: 0 5px;
    color: var(--muted);
  }
  .remove:hover {
    color: var(--text);
  }
  .new-label {
    width: 14em;
  }
  textarea {
    box-sizing: border-box;
    width: 100%;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
</style>
