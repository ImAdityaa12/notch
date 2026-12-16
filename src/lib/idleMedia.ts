// A picture the user chose to show in the idle pill: an animated GIF (or
// WebP/PNG, or a still image). It is kept in the webview's IndexedDB on this
// PC only, never in the app's files or the repo.
//
// A plain <img> would play the GIF at full rate forever, and in a transparent
// WebView2 window that recomposites the whole window every frame. Instead the
// frames are decoded once, at the small size the pill shows them, and the
// idle ticker draws them (15 fps, paused with the other idle motion).
import { useEffect, useState, useSyncExternalStore } from "react";
import { useIsland } from "../store/island";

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

/* ---------- Choosing a file ---------- */

let input: HTMLInputElement | null = null;

/** Opens the file dialog and keeps what the user picks. The input lives on
 *  the page, not in the Settings panel, and the island holds open while the
 *  dialog is up (`picking`): moving the cursor to the dialog would otherwise
 *  close the island and drop the choice. */
export function pickIdleMedia() {
  const done = () => useIsland.getState().set({ picking: false });
  if (!input) {
    input = document.createElement("input");
    input.type = "file";
    input.accept = "image/gif,image/webp,image/png,image/apng,image/jpeg";
    input.style.display = "none";
    document.body.appendChild(input);
    input.addEventListener("change", () => {
      const file = input?.files?.[0];
      if (file) void setIdleMedia(file);
      if (input) input.value = "";
      done();
    });
    input.addEventListener("cancel", done);
  }
  useIsland.getState().set({ picking: true });
  // Backstop for a dialog closed without a "cancel" event: the window loses
  // focus to the dialog and gets it back when the dialog goes away, and any
  // "change" comes before that.
  window.addEventListener(
    "blur",
    () => window.addEventListener("focus", () => setTimeout(done, 1000), { once: true }),
    { once: true },
  );
  input.click();
}

/* ---------- Decoding ---------- */

export type Frames = {
  /** Pixel size of every frame. */
  w: number;
  h: number;
  bitmaps: ImageBitmap[];
  /** When each frame ends, in seconds from the start of the loop. */
  ends: number[];
  total: number;
};

const MAX_FRAMES = 240;
/** Frames wider than this are scaled down: the island is at most 456 CSS px
 *  wide and the picture sits under a tint, so more detail is wasted memory. */
const MAX_WIDTH = 360;

/** Decodes `blob` into frames at its own shape, at most MAX_WIDTH px wide.
 *  Null while decoding or on failure. */
export function useFrames(blob: Blob | null) {
  const [frames, setFrames] = useState<Frames | null>(null);

  useEffect(() => {
    setFrames(null);
    if (!blob) return;
    let cancelled = false;
    const made: ImageBitmap[] = [];
    const fit = (iw: number, ih: number) => {
      const w = Math.min(MAX_WIDTH, iw);
      return { w: Math.round(w), h: Math.round((w * ih) / iw) };
    };

    (async () => {
      const ends: number[] = [];
      let total = 0;
      let box = { w: 1, h: 1 };

      if ("ImageDecoder" in window && (await ImageDecoder.isTypeSupported(blob.type))) {
        const decoder = new ImageDecoder({ data: blob.stream(), type: blob.type });
        await decoder.tracks.ready;
        const count = Math.min(MAX_FRAMES, decoder.tracks.selectedTrack?.frameCount ?? 1);
        for (let i = 0; i < count && !cancelled; i++) {
          const { image } = await decoder.decode({ frameIndex: i });
          if (i === 0) box = fit(image.displayWidth, image.displayHeight);
          made.push(
            await createImageBitmap(image, {
              resizeWidth: box.w,
              resizeHeight: box.h,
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
        box = fit(first.width, first.height);
        made.push(
          await createImageBitmap(first, {
            resizeWidth: box.w,
            resizeHeight: box.h,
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
  }, [blob]);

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
