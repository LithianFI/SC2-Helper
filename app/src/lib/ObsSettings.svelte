<script lang="ts">
  // Settings → OBS: switches scenes as SC2's state changes and records each game, both off by default.
  import { onMount } from "svelte";
  import { obsSceneNames, obsStatus, setObsSettings, type ObsSettings, type ObsStatus } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  const MIN_PORT = 1;
  const MAX_PORT = 65535;
  const MAX_HOLD_SECONDS = 60;
  type SceneKey = "outOfGameScene" | "inGameScene" | "loadingScene";
  const SCENE_PICKS: { key: SceneKey; label: string; empty: string; hint: string }[] = [
    { key: "outOfGameScene", label: "Out of game", empty: "Don't switch", hint: "Menus, score screen, SC2 closed" },
    { key: "inGameScene", label: "In game", empty: "Don't switch", hint: "While you play" },
    {
      key: "loadingScene",
      label: "Loading screen",
      empty: "Same as in game",
      hint: "A cover scene here keeps the opponent's name off stream",
    },
  ];

  let status = $state<ObsStatus | null>(null);
  let failure = $state<Failure | null>(null);
  /** OBS's scenes, once a test connection listed them. */
  let scenes = $state<string[] | null>(null);
  let testNote = $state<string | null>(null);
  let isTesting = $state(false);

  const isWhole = (value: number, min: number, max: number) => Number.isInteger(value) && value >= min && value <= max;

  async function save(next: ObsSettings) {
    try {
      status = await setObsSettings(next);
      failure = null;
    } catch (error) {
      failure = describeFailure("Could not change the OBS settings.", error);
    }
  }

  function change(patch: Partial<ObsSettings>) {
    if (status) save({ ...status.settings, ...patch });
  }

  async function test() {
    if (!status) return;
    isTesting = true;
    testNote = null;
    try {
      scenes = await obsSceneNames(status.settings);
      testNote = `Connected: OBS has ${scenes.length} scene${scenes.length === 1 ? "" : "s"}.`;
      failure = null;
    } catch (error) {
      failure = describeFailure("Could not reach OBS.", error);
    } finally {
      isTesting = false;
    }
    // The background connection's state may have changed too.
    status = await obsStatus().catch(() => status);
  }

  /** OBS's scenes, plus a saved one OBS no longer has (or not yet listed), so it still shows. */
  function sceneOptions(saved: string): string[] {
    const listed = scenes ?? [];
    return saved && !listed.includes(saved) ? [saved, ...listed] : listed;
  }

  onMount(() => {
    obsStatus().then(
      (current) => {
        status = current;
        if (current.settings.isEnabled) {
          obsSceneNames(current.settings).then(
            (names) => (scenes = names),
            () => {},
          );
        }
      },
      (error) => (failure = describeFailure("Could not load the OBS settings.", error)),
    );
  });
</script>

<section class="panel">
  <h3 class="heading">OBS</h3>
  {#if status}
    {@const settings = status.settings}
    <label>
      <input type="checkbox" checked={settings.isEnabled} onchange={(event) => change({ isEnabled: event.currentTarget.checked })} />
      Switch OBS scenes with the game
    </label>
    <label>
      <input type="checkbox" checked={settings.recordsGames} onchange={(event) => change({ recordsGames: event.currentTarget.checked })} />
      Record each game
    </label>
    <p class="muted hint">
      OBS records from the loading screen until the game has ended, into its own recording folder; the game's page then
      has "Open recording". If OBS is already recording, that recording is left alone.
    </p>
    <div class="row">
      <label>
        Address
        <input
          class="host"
          type="text"
          value={settings.host}
          onchange={(event) => {
            const host = event.currentTarget.value.trim();
            if (host) change({ host });
          }}
        />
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
      <label>
        Password
        <input
          type="password"
          autocomplete="off"
          value={settings.password}
          onchange={(event) => change({ password: event.currentTarget.value })}
        />
      </label>
      <button onclick={test} disabled={isTesting}>{isTesting ? "Connecting…" : "Test connection"}</button>
    </div>
    <p class="muted hint">
      In OBS (28 or later): Tools → WebSocket Server Settings → Enable WebSocket server. "Show Connect Info" there gives
      the port and password. OBS can be started before or after this app.
    </p>
    <div class="scenes">
      {#each SCENE_PICKS as pick (pick.key)}
        <label title={pick.hint}>
          <span class="scene-label">{pick.label}</span>
          <select value={settings[pick.key]} onchange={(event) => change({ [pick.key]: event.currentTarget.value })}>
            <option value="">{pick.empty}</option>
            {#each sceneOptions(settings[pick.key]) as scene (scene)}
              <option value={scene}>{scene}{scenes && !scenes.includes(scene) ? " (not in OBS)" : ""}</option>
            {/each}
          </select>
          <span class="muted hint">{pick.hint}</span>
        </label>
      {/each}
    </div>
    {#if scenes === null}
      <p class="muted hint">Test the connection to list OBS's scenes.</p>
    {/if}
    <label>
      Keep the game on stream (and recording) for
      <input
        class="number"
        type="number"
        min="0"
        max={MAX_HOLD_SECONDS}
        value={settings.holdSeconds}
        onchange={(event) => {
          const holdSeconds = Number(event.currentTarget.value);
          if (isWhole(holdSeconds, 0, MAX_HOLD_SECONDS)) change({ holdSeconds });
        }}
      />
      seconds after it ends
    </label>
    <label>
      <input
        type="checkbox"
        checked={settings.switchesForReplays}
        onchange={(event) => change({ switchesForReplays: event.currentTarget.checked })}
      />
      Also switch for replays
    </label>
    <p class="muted hint">
      Scenes switch only when the game's state changes, so a scene you pick by hand stays until then.
    </p>
    {#if settings.isEnabled || settings.recordsGames}
      {#if status.connection.problem}
        <p class="error hint">{status.connection.problem}</p>
      {:else if status.connection.isConnected}
        <p class="muted hint">Connected to OBS.</p>
      {/if}
    {/if}
    {#if testNote}<p class="muted hint">{testNote}</p>{/if}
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
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-4);
  }
  .host {
    width: 10em;
  }
  .number {
    width: 6em;
  }
  .scenes {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
  .scene-label {
    min-width: 8em;
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
