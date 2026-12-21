<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    addTrainingFolder,
    recalibrateWinModel,
    removeTrainingFolder,
    resetWinModel,
    winModelStatus,
    type LibraryStatus,
    type WinModelComparison,
    type WinModelStatus,
  } from "./api";
  import { describeFailure, type Failure } from "./errors";
  import ErrorNote from "./ErrorNote.svelte";
  import { endedAt } from "./format";

  /** `status`: the library's, which carries recalibration progress and its outcome. */
  let { status }: { status: LibraryStatus | null } = $props();

  const PERCENT = 100;

  let model = $state<WinModelStatus | null>(null);
  let error = $state<Failure | null>(null);
  let isSaving = $state(false);

  const isTraining = $derived(status?.isTraining ?? false);
  const report = $derived(model?.report ?? null);
  /** Your own games say most about the chances you'll see; all games when you have none held out. */
  const calibrationSource = $derived(report?.ownTest ?? report?.test ?? null);

  async function load() {
    try {
      model = await winModelStatus();
    } catch (failure) {
      error = describeFailure("Could not read the win model's settings.", failure);
    }
  }

  async function save(change: () => Promise<void>, failureSummary: string) {
    isSaving = true;
    try {
      await change();
      error = null;
      await load();
    } catch (failure) {
      error = describeFailure(failureSummary, failure);
    } finally {
      isSaving = false;
    }
  }

  async function addFolder() {
    const picked = await open({ directory: true, title: "Choose a folder of replays to train the win model on" });
    if (typeof picked === "string") await save(() => addTrainingFolder(picked), "Could not add the folder.");
  }

  // Reads the model again when a recalibration finishes (or the library otherwise changes).
  $effect(() => {
    if (!isTraining) load();
  });

  const percent = (share: number) => `${(share * PERCENT).toFixed(1)}%`;
</script>

<section class="panel">
  <h3 class="heading">Win model</h3>
  <p class="intro">
    Game pages chart each 1v1's chance to win from workers, income, bank, army and resources invested. The model
    behind it was fitted to real games: game pages use
    {#if model?.isCustom && report}
      one recalibrated to your library on {endedAt(report.trainedAtUnix)}.
    {:else}
      the built-in one.
    {/if}
  </p>
  {#if model?.isOutdated}
    <p class="warn">
      Your recalibrated model was made for an earlier version of the model's inputs, so game pages use the built-in one
      until you recalibrate.
    </p>
  {/if}
  <div class="actions">
    <button
      class="primary"
      disabled={isSaving || isTraining}
      onclick={() => save(recalibrateWinModel, "Could not start recalibrating.")}
    >
      {isTraining ? "Recalibrating…" : "Recalibrate"}
    </button>
    {#if model?.isCustom}
      <button disabled={isSaving || isTraining} onclick={() => save(resetWinModel, "Could not go back to the built-in model.")}>
        Use built-in model
      </button>
    {/if}
  </div>
  <p class="muted hint">
    Refits the model to your games, the reference games and the training folders below: one game in five is held out
    to score it. Needs {model?.minTrainingGames ?? 100} usable games (1v1s between humans with a winner).
  </p>
  {#if isTraining && status}
    <p class="muted">Reading replays… {status.trainingDone.toLocaleString()} / {status.trainingTotal.toLocaleString()}</p>
  {:else if status?.trainingError}
    <p class="warn">Kept the model it had: {status.trainingError}</p>
  {/if}

  {#if report}
    <h4>Last recalibration</h4>
    <p class="muted hint">
      Fitted on {report.trainingGames.toLocaleString()} games, scored on {report.testGames.toLocaleString()} held out. Lower
      log loss and Brier are better; a coin flip scores 0.693 and 0.250. "Before" is the model it replaced; "Lead only"
      is the resources-invested lead that "Decided" uses.
    </p>
    {@render comparison("All held-out games", report.testGames, report.test)}
    {#if report.ownTest}
      {@render comparison("Your held-out games", report.ownTestGames, report.ownTest)}
    {/if}
    {#if calibrationSource && calibrationSource.calibration.length > 0}
      <table class="data-table">
        <caption>Is it right when it's sure? ({report.ownTest ? "your games" : "all games"})</caption>
        <thead>
          <tr><th>Favourite's chance</th><th class="num">Predicted</th><th class="num">Won</th><th class="num">Moments</th></tr>
        </thead>
        <tbody>
          {#each calibrationSource.calibration as bin (bin.fromPercent)}
            <tr>
              <td>{bin.fromPercent}–{bin.fromPercent + 10}%</td>
              <td class="num">{percent(bin.predicted)}</td>
              <td class="num">{percent(bin.actual)}</td>
              <td class="num">{bin.samples.toLocaleString()}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}

  <h4>Training folders</h4>
  {#each model?.trainingFolders ?? [] as folder (folder)}
    <div class="folder">
      <span class="path">{folder}</span>
      <button
        class="danger"
        disabled={isSaving || isTraining}
        onclick={() => save(() => removeTrainingFolder(folder), "Could not remove the folder.")}
      >
        Remove
      </button>
    </div>
  {:else}
    <p class="muted">No training folders.</p>
  {/each}
  <div><button disabled={isSaving || isTraining} onclick={addFolder}>Add folder…</button></div>
  <p class="muted hint">
    More replays to learn from, such as ladder games near your level. They are only read when recalibrating: they never
    appear among your games or set benchmarks, unlike reference folders.
  </p>
  {#if error}<ErrorNote failure={error} />{/if}
</section>

{#snippet comparison(title: string, games: number, scores: WinModelComparison)}
  <table class="data-table">
    <caption>{title} ({games.toLocaleString()})</caption>
    <thead>
      <tr><th>Model</th><th class="num">Accuracy</th><th class="num">Log loss</th><th class="num">Brier</th></tr>
    </thead>
    <tbody>
      {#each [["New", scores.fitted], ["Before", scores.previous], ["Lead only", scores.leadOnly]] as const as [name, row] (name)}
        <tr>
          <td>{name}</td>
          <td class="num">{percent(row.accuracy)}</td>
          <td class="num">{row.logLoss.toFixed(3)}</td>
          <td class="num">{row.brier.toFixed(3)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
{/snippet}

<style>
  section {
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .intro {
    margin: 0;
  }
  .actions {
    display: flex;
    gap: var(--space-2);
  }
  h4 {
    margin: var(--space-2) 0 0;
  }
  caption {
    text-align: left;
    padding-bottom: var(--space-1);
    color: var(--muted);
  }
  td,
  th {
    padding: 4px 12px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .path {
    font-family: monospace;
    overflow-wrap: anywhere;
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
