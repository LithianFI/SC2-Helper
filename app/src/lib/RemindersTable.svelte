<script lang="ts">
  import Info from "./Info.svelte";
  import { emptyReminder, MIN_EVERY_SECONDS, reminderProblem, type ReminderDraft } from "./reminders";

  /** Edited in place; the owner decides when to save. */
  let { reminders = $bindable() }: { reminders: ReminderDraft[] } = $props();

  function add() {
    reminders.push(emptyReminder(reminders.at(-1)?.time ?? "1:00"));
  }

  function remove(index: number) {
    reminders.splice(index, 1);
  }
</script>

{#if reminders.length > 0}
  <table class="data-table">
    <colgroup>
      <col class="time-column" />
      <col class="every-column" />
      <col class="time-column" />
      <col />
      <col class="say-column" />
      <col class="actions-column" />
    </colgroup>
    <thead>
      <tr>
        <th>Time</th>
        <th>
          <span class="nowrap">Every<Info
            label="Every"
            text={`Repeat every this many seconds (at least ${MIN_EVERY_SECONDS}). Empty: once.`}
          /></span>
        </th>
        <th><span class="nowrap">Until<Info label="Until" text="The last time it repeats (m:ss). Empty: all game." /></span></th>
        <th>Text</th>
        <th><span class="nowrap">Say<Info label="Say" text="Spoken instead of the text, if set." align="end" /></span></th>
        <th></th>
      </tr>
    </thead>
    <tbody>
      {#each reminders as reminder, index (index)}
        <tr class:invalid={reminderProblem(reminder) !== null}>
          <td><input class="quiet" bind:value={reminder.time} placeholder="m:ss" aria-label="Time" /></td>
          <td><input class="quiet" bind:value={reminder.every} placeholder="once" aria-label="Every (seconds)" /></td>
          <td><input class="quiet" bind:value={reminder.until} placeholder="m:ss" aria-label="Until" /></td>
          <td><input class="quiet" bind:value={reminder.text} aria-label="Text" /></td>
          <td><input class="quiet" bind:value={reminder.say} aria-label="Say" /></td>
          <td>
            <button class="icon" title="Remove reminder" aria-label="Remove reminder" onclick={() => remove(index)}>✕</button>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
{/if}
<button class="add" onclick={add}>Add reminder</button>

<style>
  table {
    table-layout: fixed;
  }
  th {
    padding: 4px;
  }
  /* Inputs already separate the rows. */
  td {
    padding: 1px 4px;
    border-bottom: none;
  }
  td input {
    width: 100%;
    box-sizing: border-box;
  }
  tr.invalid input {
    border-bottom-color: var(--loss);
  }
  .time-column {
    width: 5.5em;
  }
  .every-column {
    width: 5em;
  }
  .say-column {
    width: 25%;
  }
  .actions-column {
    width: 2.5em;
  }
  .add {
    margin-top: var(--space-2);
    align-self: flex-start;
  }
</style>
