<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import {
    addReferenceFolder,
    addStarcraftFolder,
    listAccounts,
    removeReferenceFolder,
    removeStarcraftFolder,
    setAccountIncluded,
    type AccountRow,
    type AccountsView,
    type LibraryStatus,
  } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  let { status }: { status: LibraryStatus | null } = $props();

  /** Battle.net region ids as they appear in profile folder names. */
  const REGION_NAMES: Record<number, string> = { 1: "Americas", 2: "Europe", 3: "Korea", 5: "China" };

  let view = $state<AccountsView | null>(null);
  let error = $state<Failure | null>(null);
  /** Set while a change is saving, so double clicks don't send it twice. */
  let isSaving = $state(false);

  const referenceFolders = $derived(status?.referenceFolders ?? []);

  async function load() {
    try {
      view = await listAccounts();
    } catch (failure) {
      error = describeFailure("Could not find your replay folders.", failure);
    }
  }

  /** Runs a change, then reads the accounts again, as the change can add or remove some. */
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

  async function pickFolder(title: string): Promise<string | null> {
    const picked = await open({ directory: true, title });
    return typeof picked === "string" ? picked : null;
  }

  async function addStarcraft() {
    const picked = await pickFolder("Choose the StarCraft II folder in your Documents (it holds an Accounts folder)");
    if (picked) await save(() => addStarcraftFolder(picked), "Could not add the folder.");
  }

  async function addReference() {
    const picked = await pickFolder("Choose a folder of replays to compare against, e.g. a pro replay pack");
    if (picked) await save(() => addReferenceFolder(picked), "Could not add the folder.");
  }

  function regionName(region: number): string {
    return REGION_NAMES[region] ?? `Region ${region}`;
  }

  /** Names tell people sharing a PC apart; the account number is the fallback. */
  function accountLabel(account: AccountRow): string {
    const names = [...new Set(account.profiles.flatMap((profile) => (profile.name ? [profile.name] : [])))];
    return names.length > 0 ? names.join(", ") : `Account ${account.id}`;
  }

  $effect(() => {
    load();
  });
</script>

<section class="panel">
  <h3 class="heading">Your accounts</h3>
  {#if view === null}
    {#if !error}<p class="muted">Looking for StarCraft II folders…</p>{/if}
  {:else}
    {#each view.accounts as account (account.id)}
      <div class="account">
        <label>
          <input
            type="checkbox"
            checked={account.isIncluded}
            disabled={isSaving}
            onchange={(event) => {
              const isIncluded = event.currentTarget.checked;
              save(() => setAccountIncluded(account.id, isIncluded), "Could not change the account.");
            }}
          />
          <span class="name">{accountLabel(account)}</span>
          <span class="muted">Account {account.id}</span>
        </label>
        {#each account.profiles as profile (profile.path)}
          <div class="profile">
            <span>{profile.name ?? "No replays yet"} · {regionName(profile.region)}</span>
            <span class="path muted" title={profile.toon}>{profile.path}</span>
          </div>
        {/each}
      </div>
    {:else}
      <p class="muted">No StarCraft II accounts found. Add the game's folder below.</p>
    {/each}
    <p class="muted hint">
      Games of unticked accounts are removed from the library; the replay files stay, and ticking the account
      again imports them back.
    </p>
  {/if}
</section>

<section class="panel">
  <h3 class="heading">StarCraft II folders</h3>
  {#each view?.starcraftFolders ?? [] as folder (folder.path)}
    <div class="folder">
      <span class="path">{folder.path}</span>
      {#if folder.isAdded}
        <button class="danger" disabled={isSaving} onclick={() => save(() => removeStarcraftFolder(folder.path), "Could not remove the folder.")}>
          Remove
        </button>
      {:else}
        <span class="muted">Found automatically</span>
      {/if}
    </div>
  {:else}
    {#if view}<p class="muted">None found automatically.</p>{/if}
  {/each}
  <div><button class="primary" disabled={isSaving} onclick={addStarcraft}>Add folder…</button></div>
  <p class="muted hint">Only needed if the game's folder was not found, e.g. on another drive.</p>
</section>

<section class="panel">
  <h3 class="heading">Reference replay folders</h3>
  {#each referenceFolders as folder (folder)}
    <div class="folder">
      <span class="path">{folder}</span>
      <button
        class="danger"
        disabled={isSaving}
        onclick={() => save(() => removeReferenceFolder(folder), "Could not remove the folder.")}
        title="Removes its games from the library; the files stay"
      >
        Remove
      </button>
    </div>
  {:else}
    <p class="muted">No folders yet. Subfolders are included, so a whole replay pack can be added at once.</p>
  {/each}
  <div><button class="primary" disabled={isSaving} onclick={addReference}>Add folder…</button></div>
  <p class="muted hint">Games to compare against on the Benchmarks and My stats tabs, such as pro replay packs.</p>
</section>

{#if error}<ErrorNote failure={error} />{/if}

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
  .account + .account {
    margin-top: var(--space-2);
  }
  .name {
    font-weight: 600;
  }
  .profile {
    display: flex;
    flex-direction: column;
    padding-left: var(--space-5);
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
  .profile .path {
    font-size: 12px;
  }
  .hint {
    margin: 0;
    font-size: 12px;
  }
</style>
