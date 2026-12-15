<script lang="ts">
  import type { ListSort } from "./api";
  import type { SortOption } from "./listSort";

  let { sort, options, onChange }: { sort: ListSort; options: SortOption[]; onChange: (next: ListSort) => void } =
    $props();

  function pickKey(key: string) {
    const option = options.find((candidate) => candidate.key === key);
    onChange({ key, isDescending: option?.isDescendingFirst ?? false });
  }

  const directionLabel = $derived(sort.isDescending ? "Descending" : "Ascending");
</script>

<span class="sort">
  <label>
    Sort
    <select value={sort.key} onchange={(event) => pickKey(event.currentTarget.value)}>
      {#each options as option (option.key)}<option value={option.key}>{option.label}</option>{/each}
    </select>
  </label>
  <button
    class="icon"
    title="{directionLabel}; click to reverse"
    aria-label="{directionLabel}; click to reverse"
    onclick={() => onChange({ ...sort, isDescending: !sort.isDescending })}
  >
    {sort.isDescending ? "↓" : "↑"}
  </button>
</span>

<style>
  .sort,
  label {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
  }
</style>
