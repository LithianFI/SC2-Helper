<script lang="ts">
  import { draftBuildFromGame, saveBuildFromGame, type BuildDraft, type GameRef } from "./api";
  import { gameTime, parseGameTime } from "./format";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** Drafts a build order from one player's opening in the game and saves it as a build file,
   * starting with `shownPlayerId`, the player the game page shows. */
  let {
    game,
    shownPlayerId,
    onClose,
  }: { game: GameRef; shownPlayerId: number; onClose: () => void } = $props();

  // Past the opening it is no longer a build order (user decision); adjustable per build.
  const DEFAULT_CUTOFF = "6:00";

  /** Null until a draft arrives: the first one is for the shown player. */
  let playerId = $state<number | null>(null);
  let cutoffText = $state(DEFAULT_CUTOFF);
  let includeChrono = $state(true);
  let draft = $state<BuildDraft | null>(null);
  let name = $state("");
  /** Once the user types a name, a new draft no longer replaces it. */
  let isNameEdited = $state(false);
  let error = $state<Failure | null>(null);
  let savedId = $state<string | null>(null);
  let isSaving = $state(false);

  const cutoffSeconds = $derived(parseGameTime(cutoffText));
  /** Only the latest request's answer is shown, as typing can send several. */
  let latestRequest = 0;

  $effect(() => {
    const wanted = playerId ?? shownPlayerId;
    const cutoff = cutoffSeconds;
    const withChrono = includeChrono;
    if (cutoff === null) return;
    const request = ++latestRequest;
    draftBuildFromGame(game, wanted, cutoff, withChrono).then(
      (loaded) => {
        if (request !== latestRequest) return;
        draft = loaded;
        playerId = loaded.playerId;
        if (!isNameEdited) name = loaded.name;
        error = null;
      },
      (failure) => {
        if (request === latestRequest) error = describeFailure("Could not draft a build from this game.", failure);
      },
    );
  });

  async function save() {
    if (draft === null || cutoffSeconds === null) return;
    isSaving = true;
    try {
      savedId = await saveBuildFromGame(game, draft.playerId, cutoffSeconds, includeChrono, name);
      error = null;
    } catch (failure) {
      error = describeFailure("Could not save the build.", failure);
    } finally {
      isSaving = false;
    }
  }
</script>

<section class="panel">
  <h3 class="heading">Save as build</h3>
  {#if savedId !== null}
    <p>Saved as <code>{savedId}</code>. Pick it on the Live tab, or check your games against it.</p>
    <div class="actions"><button onclick={onClose}>Close</button></div>
  {:else}
    <div class="form">
      <label>
        Player
        <select
          value={playerId ?? ""}
          onchange={(event) => (playerId = Number(event.currentTarget.value))}
        >
          {#each draft?.players ?? [] as player (player.playerId)}
            <option value={player.playerId} disabled={!player.canDraft}>
              {player.name} ({player.race}){player.canDraft ? "" : " – race unknown"}
            </option>
          {/each}
        </select>
      </label>
      <label>
        Up to
        <input class="cutoff" bind:value={cutoffText} class:invalid={cutoffSeconds === null} title="Game time, m:ss" />
      </label>
      <label title="Adds each Chrono Boost and the building it went on">
        <input type="checkbox" bind:checked={includeChrono} />
        Include Chrono Boosts
      </label>
      <label class="name">
        Name
        <input bind:value={name} oninput={() => (isNameEdited = true)} />
      </label>
    </div>

    {#if error}
      <ErrorNote failure={error} />
    {/if}

    {#if draft}
      <p class="muted">
        {draft.steps.length} steps into <code>{draft.matchup}/</code>. Times marked ≈ are research estimated from
        when it finished, so may be a little early. Only the key steps are spoken (tech, expansions, upgrades, the first
        of each unit); the rest are shown. Change that on the Builds tab.
      </p>
      <ol>
        {#each draft.steps as step, index (index)}
          <li>
            <span class="time">{step.isEstimated ? "≈" : ""}{gameTime(step.atSeconds)}</span><span class="supply"
              >{step.supply ?? ""}</span
            >{step.text}
          </li>
        {/each}
      </ol>
    {/if}

    <div class="actions">
      <button class="primary" onclick={save} disabled={draft === null || cutoffSeconds === null || name.trim() === "" || isSaving}>
        Save build
      </button>
      <button onclick={onClose}>Cancel</button>
    </div>
  {/if}
</section>

<style>
  section {
    padding: var(--space-2) var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-5);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .name {
    flex: 1;
    min-width: 260px;
  }
  .name input {
    flex: 1;
  }
  .cutoff {
    width: 4em;
  }
  .invalid {
    border-color: var(--loss);
  }
  ol {
    margin: 0;
    padding: 0;
    list-style: none;
    columns: 3 200px;
    column-gap: var(--space-5);
  }
  li {
    padding: 1px 0;
    break-inside: avoid;
  }
  .time {
    display: inline-block;
    width: 52px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .supply {
    display: inline-block;
    width: 32px;
    font-variant-numeric: tabular-nums;
  }
  .actions {
    display: flex;
    gap: var(--space-2);
  }
  p {
    margin: 0;
  }
</style>
