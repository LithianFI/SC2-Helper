<script lang="ts">
  // Settings → Stream: pages for OBS Browser Sources (post-game card, session score, opponent card, build
  // panel), each off by default.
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

  type PageKey = "isSessionEnabled" | "isOpponentEnabled" | "isBuildEnabled";
  /** The pages besides the card, each a path under the server's address. */
  const PAGES: { key: PageKey; path: string; label: string; hint: string }[] = [
    {
      key: "isSessionEnabled",
      path: "session",
      label: "Session score",
      hint: "Wins and losses this session; back to 0–0 an hour after the last game.",
    },
    {
      key: "isOpponentEnabled",
      path: "opponent",
      label: "Opponent card",
      hint: "While a 1v1 loads and for 20 s: their name, race, MMR, your record against them and their usual openings. Your notes and labels never show.",
    },
    {
      key: "isBuildEnabled",
      path: "build",
      label: "Build panel",
      hint: "While you play with a build: the step you're on and the next three. OBS's stream delay (Settings → Advanced) applies to it like the rest of the stream.",
    },
  ];
  const SESSION_PARTS: { key: "showsSessionMmr" | "showsSessionStreak"; label: string }[] = [
    { key: "showsSessionMmr", label: "MMR change" },
    { key: "showsSessionStreak", label: "Streak" },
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
      failure = describeFailure("Could not change the stream pages.", error);
      // The pages may have been turned back off.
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
    {@const address = status.address}
    <p class="muted hint">
      Pages for OBS (or any streaming app): add each one you turn on as a Browser Source with its address, then place
      and size it. They're served only on this PC, and only while at least one is on.
    </p>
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

    <h4 class="subheading">Post-game card</h4>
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
    <div class="parts">
      {#each PARTS as part (part.key)}
        <label>
          <input type="checkbox" checked={settings[part.key] as boolean} onchange={(event) => change({ [part.key]: event.currentTarget.checked })} />
          {part.label}
        </label>
      {/each}
    </div>
    {#if address && settings.isEnabled}
      <div class="address">
        <code>{address}</code>
        <button onclick={() => copyAddress(address)}>Copy</button>
        <button onclick={sendTest} disabled={!recap} title="Shows the latest game's card on the page now">Send test card</button>
      </div>
      <p class="muted hint">
        The card shows after a 1v1 once its replay is saved, unless the next game has already started; the page is
        empty otherwise.
      </p>
    {/if}

    {#each PAGES as page (page.key)}
      <h4 class="subheading">{page.label}</h4>
      <label>
        <input type="checkbox" checked={settings[page.key]} onchange={(event) => change({ [page.key]: event.currentTarget.checked })} />
        Show the {page.label.toLowerCase()} page
      </label>
      <p class="muted hint">{page.hint}</p>
      {#if page.key === "isSessionEnabled"}
        <div class="parts">
          {#each SESSION_PARTS as part (part.key)}
            <label>
              <input type="checkbox" checked={settings[part.key]} onchange={(event) => change({ [part.key]: event.currentTarget.checked })} />
              {part.label}
            </label>
          {/each}
        </div>
      {/if}
      {#if address && settings[page.key]}
        {@const pageAddress = `${address}${page.path}`}
        <div class="address">
          <code>{pageAddress}</code>
          <button onclick={() => copyAddress(pageAddress)}>Copy</button>
        </div>
      {/if}
    {/each}

    {#if address}
      <p class="muted hint">
        Start this app before OBS. If OBS was opened first, refresh each Browser Source (its properties have a refresh
        button) once the app is running, or it stays empty. To restyle a page, use the Browser Source's Custom CSS, e.g.
        <code>:root {"{"} --text: gold; {"}"}</code>.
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
  .subheading {
    margin: var(--space-2) 0 0;
    font-size: 13px;
  }
</style>
