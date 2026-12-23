<script lang="ts">
  // Settings → Stream: the post-game card for an OBS Browser Source, off by default.
  import { onMount } from "svelte";
  import { setStreamSettings, streamStatus, type StreamSettings, type StreamStatus } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import type { Recap } from "./recap";
  import { streamTestCard } from "./streamTrigger";

  /** The latest game, for "Send test card". */
  let { recap }: { recap: Recap | null } = $props();

  const MIN_PORT = 1024;
  const MAX_PORT = 65535;
  const MIN_SECONDS = 5;
  const MAX_SECONDS = 120;
  const PARTS: { key: keyof StreamSettings; label: string }[] = [
    { key: "showsOpponent", label: "Opponent's name" },
    { key: "showsMmr", label: "Your MMR before the game" },
    { key: "showsFigures", label: "Figures against your average" },
    { key: "showsWentWell", label: "Went well" },
    { key: "showsCostYou", label: "Cost you" },
  ];

  let status = $state<StreamStatus | null>(null);
  let failure = $state<Failure | null>(null);
  let note = $state<string | null>(null);

  const isWhole = (value: number, min: number, max: number) => Number.isInteger(value) && value >= min && value <= max;

  async function save(next: StreamSettings) {
    note = null;
    try {
      status = await setStreamSettings(next);
      failure = null;
    } catch (error) {
      failure = describeFailure("Could not change the stream card.", error);
      // The card may have been turned back off.
      status = await streamStatus().catch(() => status);
    }
  }

  function change(patch: Partial<StreamSettings>) {
    if (status) save({ ...status.settings, ...patch });
  }

  async function sendTest() {
    if (!recap) return;
    try {
      const isShown = await streamTestCard(recap);
      note = isShown ? "Sent: it shows on the page now." : "Not sent: the stream card is off.";
      failure = null;
    } catch (error) {
      failure = describeFailure("Could not send the test card.", error);
    }
  }

  function copyAddress(address: string) {
    navigator.clipboard.writeText(address).then(
      () => (note = "Address copied."),
      (error) => (failure = describeFailure("Could not copy the address.", error)),
    );
  }

  onMount(() => {
    streamStatus().then(
      (current) => (status = current),
      (error) => (failure = describeFailure("Could not load the stream card settings.", error)),
    );
  });
</script>

<section class="panel">
  <h3 class="heading">Stream</h3>
  {#if status}
    {@const settings = status.settings}
    <label>
      <input type="checkbox" checked={settings.isEnabled} onchange={(event) => change({ isEnabled: event.currentTarget.checked })} />
      Show a card on stream after each 1v1
    </label>
    <label>
      Show it for
      <input
        class="number"
        type="number"
        min={MIN_SECONDS}
        max={MAX_SECONDS}
        value={settings.seconds}
        onchange={(event) => {
          const seconds = Number(event.currentTarget.value);
          if (isWhole(seconds, MIN_SECONDS, MAX_SECONDS)) change({ seconds });
        }}
      />
      seconds
    </label>
    <label>
      Port
      <input
        class="number"
        type="number"
        min={MIN_PORT}
        max={MAX_PORT}
        value={settings.port}
        onchange={(event) => {
          const port = Number(event.currentTarget.value);
          if (isWhole(port, MIN_PORT, MAX_PORT)) change({ port });
        }}
      />
    </label>
    <div class="parts">
      {#each PARTS as part (part.key)}
        <label>
          <input type="checkbox" checked={settings[part.key] as boolean} onchange={(event) => change({ [part.key]: event.currentTarget.checked })} />
          {part.label}
        </label>
      {/each}
    </div>
    {#if status.address}
      {@const address = status.address}
      <div class="address">
        <code>{address}</code>
        <button onclick={() => copyAddress(address)}>Copy</button>
        <button onclick={sendTest} disabled={!recap} title="Shows the latest game's card on the page now">Send test card</button>
      </div>
      <p class="muted hint">
        In OBS, add a Browser Source with this address, then place and size it. The card shows after a 1v1 once its
        replay is saved, unless the next game has already started; the page is empty otherwise.
      </p>
      <p class="muted hint">
        Start this app before OBS. If OBS was opened first, refresh the Browser Source (its properties have a
        refresh button) once the app is running, or no card will show.
      </p>
    {/if}
    {#if status.problem}<p class="error hint">{status.problem}</p>{/if}
    {#if note}<p class="muted hint">{note}</p>{/if}
  {/if}
  {#if failure}<ErrorNote {failure} />{/if}
</section>

<style>
  section {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .number {
    width: 6em;
  }
  .parts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-4);
  }
  .address {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
