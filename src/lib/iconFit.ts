// App icons arrive in every shape: a glyph lost in a large transparent
// canvas, a glyph that fills it, or a full opaque tile with its own
// background (Slack). To show them at one size, measure each once: trim the
// transparent margin, and note whether it is a full tile.
import { useEffect, useState } from "react";

export type FittedIcon = {
  /** The icon cropped to what is drawn in it. */
  url: string;
  /** Opaque to the corners: a tile of its own, to show filling the frame. */
  tile: boolean;
};

const cache = new Map<string, Promise<FittedIcon | null>>();

/** Pixels fainter than this count as empty margin. */
const EMPTY = 24;
/** Corners this opaque make a tile. */
const SOLID = 200;
/** Measure on a canvas no larger than this. */
const MAX = 128;

export function fitIcon(src: string): Promise<FittedIcon | null> {
  let job = cache.get(src);
  if (!job) {
    job = measure(src).catch(() => null);
    cache.set(src, job);
  }
  return job;
}

async function measure(src: string): Promise<FittedIcon | null> {
  const img = new Image();
  img.src = src;
  await img.decode();
  const scale = Math.min(1, MAX / Math.max(img.naturalWidth, img.naturalHeight));
  const w = Math.max(1, Math.round(img.naturalWidth * scale));
  const h = Math.max(1, Math.round(img.naturalHeight * scale));
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const g = canvas.getContext("2d", { willReadFrequently: true });
  if (!g) return null;
  g.drawImage(img, 0, 0, w, h);
  const { data } = g.getImageData(0, 0, w, h);
  const alpha = (x: number, y: number) => data[(y * w + x) * 4 + 3];

  // Probe a little inside the corners, so rounded tiles count too.
  const ix = Math.round(w * 0.15);
  const iy = Math.round(h * 0.15);
  const tile = [
    alpha(ix, iy),
    alpha(w - 1 - ix, iy),
    alpha(ix, h - 1 - iy),
    alpha(w - 1 - ix, h - 1 - iy),
  ].every((a) => a > SOLID);
  if (tile) return { url: src, tile };

  let [x0, y0, x1, y1] = [w, h, -1, -1];
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++)
      if (alpha(x, y) > EMPTY) {
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        if (y > y1) y1 = y;
      }
  if (x1 < 0) return { url: src, tile };

  // Crop to a square around what is drawn, so wide and tall glyphs keep
  // their shape.
  const side = Math.max(x1 - x0, y1 - y0) + 1;
  const cx = (x0 + x1 + 1) / 2;
  const cy = (y0 + y1 + 1) / 2;
  const out = document.createElement("canvas");
  out.width = out.height = side;
  out
    .getContext("2d")
    ?.drawImage(canvas, cx - side / 2, cy - side / 2, side, side, 0, 0, side, side);
  return { url: out.toDataURL("image/png"), tile };
}

export function useFittedIcon(src: string | null | undefined): FittedIcon | null {
  const [fitted, setFitted] = useState<FittedIcon | null>(null);
  useEffect(() => {
    setFitted(null);
    if (!src) return;
    let live = true;
    fitIcon(src).then((f) => live && setFitted(f));
    return () => {
      live = false;
    };
  }, [src]);
  return fitted;
}
