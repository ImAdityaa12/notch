import { useEffect, useRef, useState, type FocusEvent, type PointerEvent, type RefObject } from "react";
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

/** Colors taken from album art. `accent` reads on black (the player's
 *  progress bar and waveform), `light` reads on `deep`, the color the
 *  media pill is washed with. Null for grey art, or before the art loads. */
export type ArtPalette = { accent: string; light: string; deep: string };

/** The last few songs' palettes, so the pill and the player share one read
 *  and switching back to a song costs nothing. */
const palettes = new Map<string, Promise<ArtPalette | null>>();

function artPalette(src: string) {
  let p = palettes.get(src);
  if (!p) {
    p = new Promise<ArtPalette | null>((resolve) => {
      const img = new Image();
      img.onload = () => resolve(paletteOf(img));
      img.onerror = () => resolve(null);
      img.src = src;
    });
    palettes.set(src, p);
    while (palettes.size > 4) palettes.delete(palettes.keys().next().value!);
  }
  return p;
}

export function useArtPalette(src: string | null) {
  const [palette, setPalette] = useState<ArtPalette | null>(null);
  useEffect(() => {
    if (!src) {
      setPalette(null);
      return;
    }
    let cancelled = false;
    void artPalette(src).then((p) => {
      if (!cancelled) setPalette(p);
    });
    return () => {
      cancelled = true;
    };
  }, [src]);
  return palette;
}

/** The art's accent color, adjusted to read on black. This is the "moment"
 *  from the plan: the progress bar and waveform pick it up. */
export function useArtColor(src: string | null) {
  return useArtPalette(src)?.accent ?? null;
}

function paletteOf(img: HTMLImageElement): ArtPalette | null {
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
  if (s < 0.12) return null;
  const hue = Math.round(h);
  const pct = (x: number) => Math.round(x * 100);
  return {
    // Calm and readable on black.
    accent: `hsl(${hue} ${pct(Math.min(s, 0.6))}% 66%)`,
    light: `hsl(${hue} ${pct(Math.min(s, 0.5))}% 84%)`,
    // Rich but dark, so white text and the light tone stay legible.
    deep: `hsl(${hue} ${pct(Math.min(s * 1.1, 0.7))}% 30%)`,
  };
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

/** Text fields holding the keyboard. Moving from one to the next, the new
 *  one takes it before the old one lets go. */
let holders = 0;

/** Longer than Windows takes to make the island the window in front. */
const REFOCUS_MS = 150;

/** Props for a text field in the island. The island window never takes
 *  focus, so keys would go to the app behind it: while the field is in use
 *  the window takes the keyboard, and gives it back after. `onLeave` runs
 *  once the field has really lost it. With `first`, that field has the
 *  keyboard from the start: autoFocus does nothing in a window without focus. */
export function useKeyboardField<T extends HTMLElement>(onLeave?: () => void, first?: RefObject<T | null>) {
  const holding = useRef(false);
  const take = (el: T) => {
    if (holding.current) return;
    holding.current = true;
    // Already here, from the field used before.
    if (++holders > 1) return;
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
    if (--holders > 0) return;
    const s = useIsland.getState();
    s.set({ picking: false });
    // App search opened over the field and has the keyboard now.
    if (s.palette) return;
    void commands.islandKeyboard(false);
  };
  // The panel can close while the field is in use.
  useEffect(() => release, []);
  useEffect(() => {
    if (first?.current) take(first.current);
  }, []);
  return {
    onPointerDown: (e: PointerEvent<T>) => take(e.currentTarget),
    onFocus: (e: FocusEvent<T>) => take(e.currentTarget),
    onBlur: (e: FocusEvent<T>) => {
      const el = e.currentTarget;
      // Taking focus can blur and refocus the field for a moment.
      setTimeout(() => {
        if (document.hasFocus() && document.activeElement === el) return;
        release();
        onLeave?.();
      }, REFOCUS_MS);
    },
  };
}
