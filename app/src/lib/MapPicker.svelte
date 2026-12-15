<script lang="ts">
  // The maps a build is for: chosen from played maps, or typed (a new season's map before its first game).
  let { maps = $bindable(), knownMaps }: { maps: string[]; knownMaps: string[] } = $props();

  let typed = $state("");
  const offered = $derived(knownMaps.filter((map) => !maps.includes(map)));

  function add() {
    const map = typed.trim();
    if (map !== "" && !maps.includes(map)) maps.push(map);
    typed = "";
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    add();
  }
</script>

<div class="picker">
  {#each maps as map, index (map)}
    <span class="chip">
      {map}
      <button class="icon remove" aria-label="Remove {map}" title="Remove" onclick={() => maps.splice(index, 1)}>×</button>
    </span>
  {:else}
    <span class="muted">Any map</span>
  {/each}
  <input list="build-maps" placeholder="Add a map" aria-label="Add a map" bind:value={typed} onkeydown={onKeydown} />
  <button onclick={add} disabled={typed.trim() === ""}>Add</button>
  <datalist id="build-maps">
    {#each offered as map (map)}<option value={map}></option>{/each}
  </datalist>
</div>

<style>
  .picker {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }
  .remove {
    min-width: 20px;
    min-height: 20px;
    padding: 0 4px;
  }
  input {
    width: 14em;
  }
</style>
