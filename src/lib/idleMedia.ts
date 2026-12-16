// A picture the user chose to show in the idle pill: an animated GIF (or
// WebP/PNG, or a still image). It is kept in the webview's IndexedDB on this
// PC only, never in the app's files or the repo.
//
// A plain <img> would play the GIF at full rate forever, and in a transparent
// WebView2 window that recomposites the whole window every frame. Instead the
// frames are decoded once, at the small size the pill shows them, and the
// idle ticker draws them (15 fps, paused with the other idle motion).
import { useEffect, useState, useSyncExternalStore } from "react";

const DB = "notch";
const STORE = "files";
const KEY = "idle";

function open() {
  return new Promise<IDBDatabase>((resolve, reject) => {
    const req = indexedDB.open(DB, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function read(): Promise<Blob | null> {
  const db = await open();
  return new Promise((resolve, reject) => {
    const req = db.transaction(STORE).objectStore(STORE).get(KEY);
    req.onsuccess = () => resolve((req.result as Blob | undefined) ?? null);
    req.onerror = () => reject(req.error);
  });
}

async function write(blob: Blob | null) {
  const db = await open();
  return new Promise<void>((resolve, reject) => {
    const tx = db.transaction(STORE, "readwrite");
    const store = tx.objectStore(STORE);
    if (blob) store.put(blob, KEY);
    else store.delete(KEY);
    tx.oncomplete = () => resolve();
    tx.onerror = () => reject(tx.error);
  });
}

/* ---------- The chosen file, shared by every component ---------- */

let current: Blob | null = null;
let loaded = false;
const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((l) => l());
}

function subscribe(l: () => void) {
  listeners.add(l);
  if (!loaded) {
    loaded = true;
    read()
      .then((b) => {
        current = b;
        emit();
      })
      .catch(() => {});
  }
  return () => listeners.delete(l);
}

/** The chosen picture, or null for none. */
export function useIdleMedia() {
  return useSyncExternalStore(subscribe, () => current);
}

export async function setIdleMedia(blob: Blob | null) {
  await write(blob);
  current = blob;
  loaded = true;
  emit();
}

/* ---------- Decoding ---------- */

export type Frames = {
  /** CSS width and height the frames were sized for. */
  w: number;
  h: number;
  bitmaps: ImageBitmap[];
  /** When each frame ends, in seconds from the start of the loop. */
  ends: number[];
  total: number;
};

const MAX_FRAMES = 240;

/** Decodes `blob` into frames `height` CSS px tall (width follows the
 *  picture's shape, up to `maxWidth`). Null while decoding or on failure. */
export function useFrames(blob: Blob | null, height: number, maxWidth: number) {
  const [frames, setFrames] = useState<Frames | null>(null);

  useEffect(() => {
    setFrames(null);
    if (!blob) return;
    let cancelled = false;
    const made: ImageBitmap[] = [];

    (async () => {
      const dpr = window.devicePixelRatio || 1;
      const size = (iw: number, ih: number) => {
        const w = Math.min(maxWidth, (height * iw) / ih);
        return { w, h: (w * ih) / iw };
      };
      const ends: number[] = [];
      let total = 0;
      let box = { w: height, h: height };

      if ("ImageDecoder" in window && (await ImageDecoder.isTypeSupported(blob.type))) {
        const decoder = new ImageDecoder({ data: blob.stream(), type: blob.type });
        await decoder.tracks.ready;
        const count = Math.min(MAX_FRAMES, decoder.tracks.selectedTrack?.frameCount ?? 1);
        for (let i = 0; i < count && !cancelled; i++) {
          const { image } = await decoder.decode({ frameIndex: i });
          if (i === 0) box = size(image.displayWidth, image.displayHeight);
          made.push(
            await createImageBitmap(image, {
              resizeWidth: Math.round(box.w * dpr),
              resizeHeight: Math.round(box.h * dpr),
              resizeQuality: "high",
            }),
          );
          // GIF frames without a delay play at 10 fps, as browsers do.
          total += (image.duration ?? 0) / 1e6 || 0.1;
          ends.push(total);
          image.close();
        }
        decoder.close();
      } else {
        // No decoder for this type: show it as a still picture.
        const first = await createImageBitmap(blob);
        box = size(first.width, first.height);
        made.push(
          await createImageBitmap(first, {
            resizeWidth: Math.round(box.w * dpr),
            resizeHeight: Math.round(box.h * dpr),
            resizeQuality: "high",
          }),
        );
        first.close();
        total = 1;
        ends.push(1);
      }

      if (!cancelled) setFrames({ ...box, bitmaps: made, ends, total });
    })().catch(() => {
      if (!cancelled) setFrames(null);
    });

    return () => {
      cancelled = true;
      made.forEach((b) => b.close());
    };
  }, [blob, height, maxWidth]);

  return frames;
}

/** The frame showing `t` seconds into the loop. */
export function frameAt(f: Frames, t: number) {
  const at = t % f.total;
  let lo = 0;
  let hi = f.ends.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (f.ends[mid] <= at) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}
