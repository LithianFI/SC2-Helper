// Drawing helpers shared by the cards drawn on a canvas (the game export and the stream card).
import { CARD } from "./theme";

export interface TextStyle {
  size: number;
  color: string;
  weight?: number;
  maxWidth?: number;
}

export function font(size: number, weight = 400): string {
  return `${weight} ${size}px ${CARD.fontFamily}`;
}

export function text(context: CanvasRenderingContext2D, value: string, x: number, y: number, style: TextStyle) {
  context.font = font(style.size, style.weight);
  context.fillStyle = style.color;
  context.fillText(value, x, y, style.maxWidth);
}

/** A canvas of the given size and its 2D context. */
export function newCanvas(width: number, height: number): { canvas: HTMLCanvasElement; context: CanvasRenderingContext2D } {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("this window cannot draw images");
  return { canvas, context };
}

export async function canvasPng(canvas: HTMLCanvasElement): Promise<Uint8Array> {
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, "image/png"));
  if (!blob) throw new Error("the image could not be encoded");
  return new Uint8Array(await blob.arrayBuffer());
}
