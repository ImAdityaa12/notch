import { useEffect, useRef, useState, type FocusEvent, type PointerEvent } from "react";
import { useIsland } from "../store/island";
import { commands } from "./bridge";

/** Current time, refreshed every `ms` while `active`. */
export function useNow(ms: number, active = true) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!active) return;
    setNow(Date.now());
    const id = setInterval(() => setNow(Date.now()), ms);
    return () => clearInterval(id);
  }, [ms, active]);
  return now;
}

/** A color taken from album art, adjusted to read on black. This is the
 *  "moment" from the plan: the progress bar and waveform pick it up. */
export function useArtColor(src: string | null) {
  const [color, setColor] = useState<string | null>(null);
  useEffect(() => {
    if (!src) {
      setColor(null);
      return;
    }
    let cancelled = false;
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      setColor(dominantColor(img));
    };
    img.src = src;
    return () => {
      cancelled = true;
    };
  }, [src]);
  return color;
}

function dominantColor(img: HTMLImageElement): string | null {
  const size = 24;
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  ctx.drawImage(img, 0, 0, size, size);
  const data = ctx.getImageData(0, 0, size, size).data;

  // Average the pixels, weighting colorful ones over grey ones.
  let r = 0;
  let g = 0;
  let b = 0;
  let weight = 0;
  for (let i = 0; i < data.length; i += 4) {
    const [pr, pg, pb] = [data[i], data[i + 1], data[i + 2]];
    const max = Math.max(pr, pg, pb);
    const min = Math.min(pr, pg, pb);
    const w = 0.05 + (max - min) / 255;
    r += pr * w;
    g += pg * w;
    b += pb * w;
    weight += w;
  }
  const [h, s] = toHsl(r / weight, g / weight, b / weight);
  // Keep it calm and readable on black.
  const sat = Math.min(s, 0.6);
  if (sat < 0.12) return null;
  return `hsl(${Math.round(h)} ${Math.round(sat * 100)}% 66%)`;
}

function toHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return [h * 60, s, l];
}

/** Props for a text field in the island. The island window never takes
 *  focus, so keys would go to the app behind it: while the field is in use
 *  the window takes the keyboard, and gives it back after. */
export function useKeyboardField<T extends HTMLInputElement | HTMLTextAreaElement>() {
  const holding = useRef(false);
  const take = (el: T) => {
    if (holding.current) return;
    holding.current = true;
    // Stay open while typing, even with the cursor off the island.
    useIsland.getState().set({ picking: true });
    // Focus again once the window is active, so the caret is in the field.
    void commands.islandKeyboard(true).then(() => {
      if (holding.current) el.focus();
    });
  };
  const release = () => {
    if (!holding.current) return;
    holding.current = false;
    useIsland.getState().set({ picking: false });
    void commands.islandKeyboard(false);
  };
  // The panel can close while the field is in use.
  useEffect(() => release, []);
  return {
    onPointerDown: (e: PointerEvent<T>) => take(e.currentTarget),
    onFocus: (e: FocusEvent<T>) => take(e.currentTarget),
    onBlur: (e: FocusEvent<T>) => {
      const el = e.currentTarget;
      // Taking focus can blur and refocus the field for a moment.
      setTimeout(() => {
        if (!(document.hasFocus() && document.activeElement === el)) release();
      }, 0);
    },
  };
}
