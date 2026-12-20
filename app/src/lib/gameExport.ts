// Exports of one game for teammates: a summary card image (PNG) and the game's figures (JSON).
import type { GameDetail, GameRow } from "./api";
import { endedAt, gameTime } from "./format";
import type { TileSpec } from "./gameTiles";
import { CARD, CHART } from "./theme";

/** Bumped when the JSON's shape changes, so a later reader (e.g. the team server) can tell. */
export const EXPORT_FORMAT = "sc2-helper.game";
export const EXPORT_VERSION = 1;

/** Sized for chat previews (about 16:9). */
const WIDTH = 1200;
const HEIGHT = 675;
const PADDING = 48;
const TILE_COLUMNS = 5;
const TILE_ROWS = 2;
const TILE_TOP = 196;
const TILE_HEIGHT = 104;
const CHART_TOP = 430;
const CHART_BOTTOM = HEIGHT - 56;
const AXIS_STEP_SECONDS = 5 * 60;

/** Everything the game page shows, plus the list's metrics for own games. */
export function gameJson(detail: GameDetail, row: GameRow | null, tiles: TileSpec[]): string {
  const figures = tiles.map(({ label, group, value, detail: extra }) => ({ label, group, value, detail: extra }));
  // Left out: every unit's life, for scrubbing on the page; it would make the file many times larger.
  const { gameState: _gameState, ...game } = detail;
  const exported = {
    format: EXPORT_FORMAT,
    version: EXPORT_VERSION,
    exportedAtUnix: Math.floor(Date.now() / 1000),
    figures,
    metrics: row,
    game,
  };
  return JSON.stringify(exported, null, 2);
}

/** "2026-12-14 PvZ Old Sun Temple LE", made safe for a file name. */
export function exportFileStem(detail: GameDetail): string {
  const date = new Date(detail.endedAtUnix * 1000).toISOString().slice(0, 10);
  return `${date} ${detail.matchup} ${detail.map}`.replace(/[^\w.-]+/g, "-");
}

/** The summary card as PNG bytes. */
export async function gameCardPng(detail: GameDetail, tiles: TileSpec[]): Promise<Uint8Array> {
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("this window cannot draw images");
  drawBackground(context);
  drawHeader(context, detail);
  drawTiles(context, tiles.slice(0, TILE_COLUMNS * TILE_ROWS));
  drawChart(context, detail);
  drawFooter(context);
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error("the image could not be encoded");
  return new Uint8Array(await blob.arrayBuffer());
}

function font(size: number, weight = 400): string {
  return `${weight} ${size}px ${CARD.fontFamily}`;
}

function text(context: CanvasRenderingContext2D, value: string, x: number, y: number, style: { size: number; color: string; weight?: number; maxWidth?: number }) {
  context.font = font(style.size, style.weight);
  context.fillStyle = style.color;
  context.fillText(value, x, y, style.maxWidth);
}

function drawBackground(context: CanvasRenderingContext2D) {
  context.fillStyle = CARD.background;
  context.fillRect(0, 0, WIDTH, HEIGHT);
  context.fillStyle = CARD.accent;
  context.fillRect(0, 0, WIDTH, 4);
  context.strokeStyle = CARD.border;
  context.strokeRect(0.5, 0.5, WIDTH - 1, HEIGHT - 1);
}

function resultColor(result: GameDetail["result"]): string {
  if (result === "Win") return CARD.win;
  if (result === "Loss") return CARD.loss;
  return CARD.muted;
}

function drawHeader(context: CanvasRenderingContext2D, detail: GameDetail) {
  const title = `${detail.map} · ${detail.matchup}`;
  text(context, title, PADDING, 76, { size: 38, color: CARD.text, weight: 600, maxWidth: WIDTH - 2 * PADDING - 160 });
  const titleWidth = Math.min(context.measureText(title).width, WIDTH - 2 * PADDING - 160);
  text(context, detail.result, PADDING + titleWidth + 20, 76, { size: 38, color: resultColor(detail.result), weight: 600 });
  const players = `${detail.playerName} vs ${detail.opponents.join(", ") || "nobody"}`;
  const meta = `${players} · ${endedAt(detail.endedAtUnix)} · ${gameTime(detail.durationSeconds)}`;
  text(context, meta, PADDING, 116, { size: 22, color: CARD.muted, maxWidth: WIDTH - 2 * PADDING });
  const openings = [
    { label: "Opening", isOwn: true },
    { label: "Opponent", isOwn: false },
  ]
    .map(({ label, isOwn }) => ({ label, names: detail.tags.filter((tag) => tag.isOwn === isOwn).map((tag) => tag.name) }))
    .filter((side) => side.names.length > 0)
    .map((side) => `${side.label}: ${side.names.join(", ")}`);
  if (openings.length > 0) {
    text(context, openings.join("   ·   "), PADDING, 152, { size: 20, color: CARD.text, maxWidth: WIDTH - 2 * PADDING });
  }
}

function drawTiles(context: CanvasRenderingContext2D, tiles: TileSpec[]) {
  const width = (WIDTH - 2 * PADDING) / TILE_COLUMNS;
  tiles.forEach((tile, index) => {
    const x = PADDING + (index % TILE_COLUMNS) * width;
    const y = TILE_TOP + Math.floor(index / TILE_COLUMNS) * TILE_HEIGHT;
    const maxWidth = width - 16;
    text(context, tile.label, x, y + 20, { size: 17, color: CARD.muted, maxWidth });
    text(context, tile.value, x, y + 58, { size: 34, color: CARD.text, weight: 500, maxWidth });
    if (tile.detail) text(context, tile.detail, x, y + 84, { size: 15, color: CARD.muted, maxWidth });
  });
}

/** Workers and supply over the game, with supply blocks shaded, as on the game page. */
function drawChart(context: CanvasRenderingContext2D, detail: GameDetail) {
  const { seconds, workers, supplyUsed } = detail.series;
  if (seconds.length < 2) return;
  const left = PADDING;
  const right = WIDTH - PADDING;
  const end = Math.max(detail.durationSeconds, seconds[seconds.length - 1]);
  const top = Math.max(...supplyUsed, ...workers, 1);
  const x = (time: number) => left + (time / end) * (right - left);
  const y = (value: number) => CHART_BOTTOM - (value / top) * (CHART_BOTTOM - CHART_TOP);
  context.fillStyle = CHART.supplyBlockBand;
  for (const block of detail.supplyBlocks) {
    context.fillRect(x(block.startSeconds), CHART_TOP, x(block.endSeconds) - x(block.startSeconds), CHART_BOTTOM - CHART_TOP);
  }
  drawAxis(context, end, x);
  drawLine(context, seconds, supplyUsed, x, y, CARD.text);
  drawLine(context, seconds, workers, x, y, CHART.accent);
  text(context, "Supply", left, CHART_TOP - 10, { size: 15, color: CARD.text });
  text(context, "Workers", left + 70, CHART_TOP - 10, { size: 15, color: CHART.accent });
  if (detail.supplyBlocks.length > 0) {
    text(context, "Supply blocked", left + 150, CHART_TOP - 10, { size: 15, color: CHART.supplyBlock });
  }
}

function drawAxis(context: CanvasRenderingContext2D, end: number, x: (time: number) => number) {
  context.strokeStyle = CHART.grid;
  context.beginPath();
  context.moveTo(PADDING, CHART_BOTTOM + 0.5);
  context.lineTo(WIDTH - PADDING, CHART_BOTTOM + 0.5);
  context.stroke();
  for (let time = AXIS_STEP_SECONDS; time < end; time += AXIS_STEP_SECONDS) {
    text(context, gameTime(time), x(time) - 14, CHART_BOTTOM + 22, { size: 14, color: CHART.axis });
  }
}

function drawLine(
  context: CanvasRenderingContext2D,
  seconds: number[],
  values: number[],
  x: (time: number) => number,
  y: (value: number) => number,
  color: string,
) {
  context.strokeStyle = color;
  context.lineWidth = 2;
  context.beginPath();
  seconds.forEach((time, index) => {
    if (index === 0) context.moveTo(x(time), y(values[index]));
    else context.lineTo(x(time), y(values[index]));
  });
  context.stroke();
  context.lineWidth = 1;
}

function drawFooter(context: CanvasRenderingContext2D) {
  context.textAlign = "right";
  text(context, "SC2 Helper", WIDTH - PADDING, HEIGHT - 16, { size: 14, color: CARD.muted });
  context.textAlign = "left";
}
