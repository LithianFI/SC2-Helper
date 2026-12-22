// The post-game card shown on stream: the latest game's recap as a PNG with a transparent background.
// Only the parts the user chose are drawn, and the card shrinks to fit them.
import type { StreamSettings } from "./api";
import { canvasPng, newCanvas, text } from "./canvasText";
import { gameTime } from "./format";
import type { Recap, RecapFigure } from "./recap";
import { CARD } from "./theme";

/** Readable when scaled into a corner of a 1080p stream. */
const WIDTH = 720;
const PADDING = 24;
const RADIUS = 12;
const ACCENT_HEIGHT = 4;
const TITLE_SIZE = 26;
const LINE_SIZE = 18;
const LINE_HEIGHT = 30;
const TITLE_HEIGHT = 38;
const FIGURE_COLUMNS = 4;
const FIGURE_HEIGHT = 76;
const SECTION_GAP = 10;
const LABEL_SIZE = 14;
const VALUE_SIZE = 24;
const DELTA_SIZE = 14;

/** A horizontal strip of the card: its height and how to draw it from its top. */
interface Part {
  height: number;
  draw: (context: CanvasRenderingContext2D, top: number) => void;
}

export async function streamCardPng(recap: Recap, settings: StreamSettings): Promise<Uint8Array> {
  const parts = cardParts(recap, settings);
  const height = PADDING * 2 + parts.reduce((sum, part) => sum + part.height, 0);
  const { canvas, context } = newCanvas(WIDTH, height);
  drawPanel(context, height);
  let top = PADDING;
  for (const part of parts) {
    part.draw(context, top);
    top += part.height;
  }
  return canvasPng(canvas);
}

function cardParts(recap: Recap, settings: StreamSettings): Part[] {
  const parts = [titlePart(recap)];
  const opponent = opponentLine(recap, settings);
  if (opponent) parts.push(linePart([{ value: opponent, color: CARD.muted }]));
  if (settings.showsFigures && recap.figures.length > 0) parts.push(figuresPart(recap.figures));
  const summary = summarySpans(recap, settings);
  if (summary.length > 0) parts.push(linePart(summary, SECTION_GAP));
  return parts;
}

function drawPanel(context: CanvasRenderingContext2D, height: number) {
  context.beginPath();
  context.roundRect(0.5, 0.5, WIDTH - 1, height - 1, RADIUS);
  context.fillStyle = CARD.background;
  context.fill();
  context.strokeStyle = CARD.border;
  context.stroke();
  context.save();
  context.clip();
  context.fillStyle = CARD.accent;
  context.fillRect(0, 0, WIDTH, ACCENT_HEIGHT);
  context.restore();
}

function resultColor(result: Recap["game"]["result"]): string {
  if (result === "Win") return CARD.win;
  if (result === "Loss") return CARD.loss;
  return CARD.muted;
}

function titlePart(recap: Recap): Part {
  const { game } = recap;
  return {
    height: TITLE_HEIGHT,
    draw: (context, top) => {
      const baseline = top + TITLE_SIZE;
      const result = game.result ?? "–";
      text(context, result, PADDING, baseline, { size: TITLE_SIZE, color: resultColor(game.result), weight: 600 });
      const resultWidth = context.measureText(result).width;
      const rest = `${game.matchup ?? "–"} · ${game.map} · ${gameTime(game.durationSeconds)}`;
      const x = PADDING + resultWidth + 14;
      text(context, rest, x, baseline, { size: TITLE_SIZE, color: CARD.text, weight: 600, maxWidth: WIDTH - PADDING - x });
    },
  };
}

/** "vs Name · MMR 4123", with whichever parts are on and known. */
function opponentLine(recap: Recap, settings: StreamSettings): string | null {
  const { game } = recap;
  const pieces = [
    settings.showsOpponent && game.opponentNames.length > 0 ? `vs ${game.opponentNames.join(", ")}` : null,
    settings.showsMmr && game.mmr !== null ? `MMR ${game.mmr}` : null,
  ].filter((piece): piece is string => piece !== null);
  return pieces.length > 0 ? pieces.join(" · ") : null;
}

interface Span {
  value: string;
  color: string;
}

/** One line of text in coloured pieces, after an optional gap above it. */
function linePart(spans: Span[], gapAbove = 0): Part {
  return {
    height: gapAbove + LINE_HEIGHT,
    draw: (context, top) => {
      let x = PADDING;
      const baseline = top + gapAbove + LINE_SIZE + 4;
      for (const span of spans) {
        text(context, span.value, x, baseline, { size: LINE_SIZE, color: span.color, maxWidth: WIDTH - PADDING - x });
        x += context.measureText(span.value).width;
      }
    },
  };
}

function verdictColor(figure: RecapFigure): string {
  if (figure.verdict === "better") return CARD.win;
  if (figure.verdict === "worse") return CARD.loss;
  return CARD.muted;
}

function figuresPart(figures: RecapFigure[]): Part {
  const rows = Math.ceil(figures.length / FIGURE_COLUMNS);
  const columnWidth = (WIDTH - 2 * PADDING) / FIGURE_COLUMNS;
  return {
    height: SECTION_GAP + rows * FIGURE_HEIGHT,
    draw: (context, top) => {
      figures.forEach((figure, index) => {
        const x = PADDING + (index % FIGURE_COLUMNS) * columnWidth;
        const y = top + SECTION_GAP + Math.floor(index / FIGURE_COLUMNS) * FIGURE_HEIGHT;
        const maxWidth = columnWidth - 12;
        text(context, figure.label, x, y + LABEL_SIZE, { size: LABEL_SIZE, color: CARD.muted, maxWidth });
        text(context, figure.value, x, y + 42, { size: VALUE_SIZE, color: CARD.text, weight: 500, maxWidth });
        if (figure.delta !== null) {
          const delta = `${figure.delta} vs ${figure.average}`;
          text(context, delta, x, y + 60, { size: DELTA_SIZE, color: verdictColor(figure), maxWidth });
        }
      });
    },
  };
}

/** "Went well: X · Cost you: Y ⚠", with whichever parts are on and known. */
function summarySpans(recap: Recap, settings: StreamSettings): Span[] {
  const spans: Span[] = [];
  if (settings.showsWentWell && recap.best) {
    spans.push({ value: "Went well: ", color: CARD.muted }, { value: recap.best.label, color: CARD.win });
  }
  if (settings.showsCostYou && recap.worst) {
    if (spans.length > 0) spans.push({ value: "   ·   ", color: CARD.muted });
    const warning = recap.worst.isPastPros ? " ⚠" : "";
    spans.push({ value: "Cost you: ", color: CARD.muted }, { value: recap.worst.label + warning, color: CARD.loss });
  }
  return spans;
}
