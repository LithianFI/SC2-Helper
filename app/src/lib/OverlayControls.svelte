<script lang="ts">
  // The Live tab's overlay options: on or off, which screen and corner, and a preview to check them.
  import { onMount } from "svelte";
  import { overlaySettings, previewOverlay, setOverlaySettings, type OverlayCorner, type OverlaySettings } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";

  /** The matchup the build guide shows, for the preview. */
  let { matchup }: { matchup: string | null } = $props();

  // Laid out as on screen: top row first.
  const CORNERS: { corner: OverlayCorner; label: string }[] = [
    { corner: "topLeft", label: "Top left" },
    { corner: "topRight", label: "Top right" },
    { corner: "bottomLeft", label: "Bottom left" },
    { corner: "bottomRight", label: "Bottom right" },
  ];

  let settings = $state<OverlaySettings | null>(null);
  let failure = $state<Failure | null>(null);

  /** The select's value for "the largest screen" (a null key). */
  const LARGEST_SCREEN = "";

  async function save(isEnabled: boolean, corner: OverlayCorner, screen: string | null) {
    try {
      settings = await setOverlaySettings(isEnabled, corner, screen);
      failure = null;
    } catch (error) {
      failure = describeFailure("Could not change the overlay.", error);
    }
  }

  function preview() {
    previewOverlay(matchup).catch((error) => (failure = describeFailure("Could not show the overlay.", error)));
  }

  onMount(() => {
    overlaySettings().then(
      (current) => (settings = current),
      (error) => (failure = describeFailure("Could not load the overlay settings.", error)),
    );
  });
</script>

<section class="panel">
  <span class="heading">Overlay</span>
  {#if settings}
    {@const current = settings}
    <label class="toggle">
      <input
        type="checkbox"
        checked={current.isEnabled}
        onchange={(event) => save(event.currentTarget.checked, current.corner, current.screen)}
      />
      Show the next steps over the game
    </label>
    <label class="screen">
      Screen
      <select
        value={current.screen ?? LARGEST_SCREEN}
        disabled={!current.isEnabled}
        onchange={(event) => save(current.isEnabled, current.corner, event.currentTarget.value || null)}
      >
        <option value={LARGEST_SCREEN}>Largest screen</option>
        {#each current.screens as screen (screen.key)}
          <option value={screen.key}>{screen.label}</option>
        {/each}
        {#if current.screen && !current.screens.some((screen) => screen.key === current.screen)}
          <option value={current.screen}>Not connected (the largest is used)</option>
        {/if}
      </select>
    </label>
    <div class="corners" role="group" aria-label="Overlay corner">
      {#each CORNERS as option (option.corner)}
        <button
          class:chosen={option.corner === current.corner}
          aria-pressed={option.corner === current.corner}
          disabled={!current.isEnabled}
          onclick={() => save(current.isEnabled, option.corner, current.screen)}>{option.label}</button
        >
      {/each}
    </div>
    <button onclick={preview} disabled={!current.isEnabled} title="Shows the overlay for a few seconds">Preview</button>
    {#if current.placementNote}<p class="muted note">{current.placementNote}</p>{/if}
  {/if}
  {#if failure}<ErrorNote {failure} />{/if}
</section>

<style>
  section {
    margin-top: var(--space-4);
    padding: var(--space-2) var(--space-3);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }
  .toggle {
    display: flex;
    align-items: center;
    gap: var(--space-1);
  }
  .screen {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .corners {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-1);
    width: 100%;
  }
  .chosen {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }
  .note {
    margin: 0;
  }
</style>
