<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { fade } from "svelte/transition";
  import { generalReminders, saveGeneralReminders } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import RemindersTable from "./RemindersTable.svelte";
  import { remindersProblem, toReminder, toReminderDraft, type ReminderDraft } from "./reminders";

  /** Saved this long after the last keystroke, as the rest of Settings applies straight away. */
  const SAVE_DELAY_MILLISECONDS = 600;
  const MESSAGE_MILLISECONDS = 3000;

  let drafts = $state<ReminderDraft[] | null>(null);
  let savedJson = "";
  let error = $state<Failure | null>(null);
  let message = $state<string | null>(null);
  let pendingSave: ReturnType<typeof setTimeout> | null = null;

  const problem = $derived(drafts === null ? null : remindersProblem(drafts));

  async function save() {
    pendingSave = null;
    if (drafts === null || remindersProblem(drafts) !== null) return;
    const json = JSON.stringify(drafts);
    if (json === savedJson) return;
    try {
      await saveGeneralReminders(drafts.map(toReminder));
      savedJson = json;
      error = null;
      message = "Saved.";
    } catch (failure) {
      error = describeFailure("Could not save the reminders.", failure);
    }
  }

  $effect(() => {
    if (drafts === null || problem !== null) return;
    if (JSON.stringify(drafts) === savedJson) return;
    if (pendingSave !== null) clearTimeout(pendingSave);
    pendingSave = setTimeout(save, SAVE_DELAY_MILLISECONDS);
  });

  $effect(() => {
    if (message === null) return;
    const timer = setTimeout(() => (message = null), MESSAGE_MILLISECONDS);
    return () => clearTimeout(timer);
  });

  onMount(() => {
    generalReminders().then(
      (reminders) => {
        drafts = reminders.map(toReminderDraft);
        savedJson = JSON.stringify(drafts);
      },
      (failure) => (error = describeFailure("Could not read the reminders.", failure)),
    );
  });

  // Leaving the tab right after typing still saves.
  onDestroy(() => {
    if (pendingSave === null) return;
    clearTimeout(pendingSave);
    save();
  });
</script>

<section class="panel">
  <h3 class="heading">Reminders in every game</h3>
  <p class="muted hint">
    Spoken at their time in every game, with or without a build, e.g. "Check upgrades" every 60 s from 5:00. Saved as
    you type. A build's own reminders are on its Reminders tab.
  </p>
  {#if error}<ErrorNote failure={error} />{/if}
  {#if drafts !== null}
    <RemindersTable bind:reminders={drafts} />
  {/if}
  <div role="status">
    {#if problem}<span class="error">{problem} Not saved until fixed.</span>
    {:else if message}<span class="muted" transition:fade>{message}</span>{/if}
  </div>
</section>

<style>
  section {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
