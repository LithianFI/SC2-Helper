<script lang="ts">
  import type { GameFilters } from "./api";
  import { settingsFilterParts } from "./filters";

  /** Says what the settings hide from a list, so missing games aren't a mystery. */
  let { filters, onEdit }: { filters: GameFilters; onEdit: () => void } = $props();

  const parts = $derived(settingsFilterParts(filters));
</script>

{#if parts.length > 0}
  <span class="muted">
    Settings: {parts.join(" · ")}
    <button class="link" onclick={onEdit}>Edit</button>
  </span>
{/if}
