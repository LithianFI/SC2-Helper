<script lang="ts">
  import { mapImage, type MapArea, type MapImage, type MapView, type PlayerState } from "./api";
  import ErrorNote from "./ErrorNote.svelte";
  import { describeFailure, type Failure } from "./errors";
  import { mapAt, RECENT_SECONDS } from "./minimap";
  import { CHART } from "./theme";

  /** The map at `seconds`: structures, units near their last sighting, resources; over the map's
   * own minimap when Battle.net's cache has it, the shown player's team in its own colour. */
  let { view, seconds, players }: { view: MapView; seconds: number; players: PlayerState[] } = $props();

  const ownPlayers = $derived(players.filter((player) => player.isShownTeam).map((player) => player.playerId));
  const namesOf = (isShownTeam: boolean) =>
    players
      .filter((player) => player.isShownTeam === isShownTeam)
      .map((player) => player.name)
      .join(", ");

  /** The canvas's border, left and right. */
  const BORDER_WIDTHS = 2;
  /** Until the figure has been measured. */
  const FALLBACK_SIZE = 280;
  /** The map is at most this share of the window's height, so the scrubber stays in view. */
  const MAX_HEIGHT_SHARE = 0.62;
  /** Marks scale with the map (sizes in map cells), within these CSS pixel bounds. */
  const UNIT_CELLS = 0.7;
  const UNIT_RADIUS = { min: 2.5, max: 5 };
  const DEATH_ARM_SHARE = 1.2;
  const RESOURCE_CELLS = 0.6;
  const RESOURCE_RADIUS = { min: 1.5, max: 3.5 };
  /** Units fade from fully drawn (just seen) to this at `RECENT_SECONDS`. */
  const OLDEST_ALPHA = 0.35;
  const FIELD_ALPHA = 0.6;

  let canvas: HTMLCanvasElement | undefined = $state();
  let image = $state<MapImage | null>(null);
  let bitmap = $state<ImageBitmap | null>(null);
  let isLoading = $state(true);
  let error: Failure | null = $state(null);

  $effect(() => {
    const handles = view.cacheHandles;
    let isCurrent = true;
    isLoading = true;
    error = null;
    image = null;
    bitmap = null;
    mapImage(handles)
      .then(async (loaded) => {
        if (!isCurrent) return;
        image = loaded;
        bitmap = loaded
          ? await createImageBitmap(new ImageData(new Uint8ClampedArray(loaded.pixels), loaded.width, loaded.height))
          : null;
      })
      .catch((cause) => {
        if (isCurrent) error = describeFailure("Could not read the map's image.", cause);
      })
      .finally(() => {
        if (isCurrent) isLoading = false;
      });
    return () => {
      isCurrent = false;
    };
  });

  const area: MapArea = $derived(image?.playable ?? view.bounds);
  const cellsWide = $derived(Math.max(area.right - area.left, 1));
  const cellsHigh = $derived(Math.max(area.top - area.bottom, 1));
  let availableWidth = $state(0);
  let windowHeight = $state(0);
  const scale = $derived(
    availableWidth === 0
      ? FALLBACK_SIZE / Math.max(cellsWide, cellsHigh)
      : Math.min((availableWidth - BORDER_WIDTHS) / cellsWide, (windowHeight * MAX_HEIGHT_SHARE) / cellsHigh),
  );
  const clamp = (value: number, bounds: { min: number; max: number }) =>
    Math.min(Math.max(value, bounds.min), bounds.max);
  const unitRadius = $derived(clamp(scale * UNIT_CELLS, UNIT_RADIUS));
  const resourceRadius = $derived(clamp(scale * RESOURCE_CELLS, RESOURCE_RADIUS));
  const width = $derived(Math.round(cellsWide * scale));
  const height = $derived(Math.round(cellsHigh * scale));

  $effect(() => {
    if (!canvas || isLoading) return;
    draw(canvas, mapAt(view, seconds));
  });

  function draw(target: HTMLCanvasElement, at: ReturnType<typeof mapAt>) {
    const ratio = devicePixelRatio;
    target.width = width * ratio;
    target.height = height * ratio;
    const ctx = target.getContext("2d");
    if (!ctx) return;
    ctx.scale(ratio, ratio);
    // Map cells to CSS pixels; the image's first row is the map's highest y.
    const px = (x: number) => (x - area.left) * scale;
    const py = (y: number) => (area.top - y) * scale;
    drawField(ctx);
    for (const resource of at.resources) {
      ctx.fillStyle = resource.isGas ? CHART.vespene : CHART.minerals;
      ctx.beginPath();
      ctx.arc(px(resource.x), py(resource.y), resourceRadius, 0, Math.PI * 2);
      ctx.fill();
    }
    for (const { structure, isBuilding } of at.structures) {
      const side = Math.max(structure.size * scale, 2);
      const [left, top] = [px(structure.x) - side / 2, py(structure.y) - side / 2];
      const color = colorOf(structure.playerId);
      if (isBuilding) {
        ctx.strokeStyle = color;
        ctx.lineWidth = 1;
        ctx.strokeRect(left + 0.5, top + 0.5, side - 1, side - 1);
      } else {
        ctx.fillStyle = color;
        ctx.fillRect(left, top, side, side);
      }
    }
    for (const unit of at.units) {
      const [x, y] = [px(unit.x), py(unit.y)];
      ctx.globalAlpha = unit.hasDied ? 1 : 1 - (1 - OLDEST_ALPHA) * (unit.age / RECENT_SECONDS);
      ctx.strokeStyle = ctx.fillStyle = colorOf(unit.playerId);
      ctx.beginPath();
      if (unit.hasDied) {
        const arm = unitRadius * DEATH_ARM_SHARE;
        ctx.lineWidth = 1.5;
        ctx.moveTo(x - arm, y - arm);
        ctx.lineTo(x + arm, y + arm);
        ctx.moveTo(x + arm, y - arm);
        ctx.lineTo(x - arm, y + arm);
        ctx.stroke();
      } else {
        ctx.arc(x, y, unitRadius, 0, Math.PI * 2);
        ctx.fill();
      }
    }
    ctx.globalAlpha = 1;
  }

  function drawField(ctx: CanvasRenderingContext2D) {
    if (bitmap) {
      ctx.drawImage(bitmap, 0, 0, width, height);
      return;
    }
    ctx.globalAlpha = FIELD_ALPHA;
    ctx.fillStyle = CHART.grid;
    ctx.fillRect(0, 0, width, height);
    ctx.globalAlpha = 1;
  }

  const colorOf = (playerId: number) => (ownPlayers.includes(playerId) ? CHART.accent : CHART.enemy);
</script>

<svelte:window bind:innerHeight={windowHeight} />

<figure class="minimap" bind:clientWidth={availableWidth}>
  <canvas bind:this={canvas} style:width="{width}px" style:height="{height}px" aria-label="Minimap"></canvas>
  {#if error}<ErrorNote failure={error} />{/if}
  <figcaption class="muted">
    <span class="own">■</span> {namesOf(true)} <span class="enemy">■</span> {namesOf(false)} · hollow: building · dots: units
    seen in the last {RECENT_SECONDS} s · ×: killed
    {#if !isLoading && !image && !error}
      <br />No map image: the game hasn't downloaded this map on this computer.
    {/if}
  </figcaption>
</figure>

<style>
  .minimap {
    margin: 0;
  }
  canvas {
    margin: 0 auto;
  }
  canvas {
    display: block;
    border: 1px solid var(--border);
    border-radius: 4px;
  }
  figcaption {
    margin-top: var(--space-1);
    font-size: 12px;
  }
  .own {
    color: var(--accent);
  }
  .enemy {
    color: var(--enemy-line);
  }
</style>
