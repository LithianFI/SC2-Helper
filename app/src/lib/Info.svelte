<script lang="ts">
  /** An ⓘ that explains `label` on hover, focus or click. `align="end"` for triggers near the right edge. */
  let { label, text, align = "start" }: { label: string; text: string; align?: "start" | "end" } = $props();

  const id = $props.id();
</script>

<span class="has-popover">
  <button type="button" class="info" aria-label="About {label}" aria-describedby={id}>ⓘ</button>
  <span class="popover" class:end={align === "end"} role="tooltip" {id}>{text}</span>
</span>

<style>
  .info {
    border: none;
    background: none;
    padding: 0 2px;
    margin-left: 2px;
    color: var(--muted);
    font-size: 12px;
    line-height: 1;
    letter-spacing: normal;
    cursor: help;
  }
  .info:hover {
    color: var(--text);
  }
</style>
