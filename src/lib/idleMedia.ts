// A picture the user chose to show in the idle pill: an animated GIF (or
// WebP/PNG, or a still image). It is kept in the webview's IndexedDB on this
// PC only, never in the app's files or the repo.
//
// A plain <img> would play the GIF at full rate forever, and in a transparent
// WebView2 window that recomposites the whole window every frame. Instead the
// frames are decoded once, at the small size the pill shows them, and the
// idle ticker draws them (15 fps, paused with the other idle motion). Long
// GIFs play in full, at a lower frame rate if memory runs short.
import { useEffect, useState, useSyncExternalStore } from "react";
import { useIsland } from "../store/island";
import { IDLE_FPS } from "./ticker";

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

/** Most memory the decoded frames may take. A long GIF that would need more
 *  is kept at a lower frame rate rather than cut short. */
const BUDGET_BYTES = 24 * 1024 * 1024;
/** A stop for broken files that claim endless frames. */
const MAX_SOURCE_FRAMES = 20_000;

/** Where the frames show, in device pixels. */
export type View = { w: number; h: number };

/** Decodes `blob` into frames cut to the shape of `view` (as CSS cover
 *  would show them) and no bigger than it. Null while decoding or on
 *  failure. */
export function useFrames(blob: Blob | null, view: View) {
  const [frames, setFrames] = useState<Frames | null>(null);

  useEffect(() => {
    setFrames(null);
    if (!blob) return;
    const job = { cancelled: false };
    let done: Frames | null = null;
    decodeFrames(blob, view, job)
      .then((f) => {
        if (job.cancelled) f.bitmaps.forEach((b) => b.close());
        else setFrames((done = f));
      })
      .catch(() => {});
    return () => {
      job.cancelled = true;
      done?.bitmaps.forEach((b) => b.close());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [blob, view.w, view.h]);

  return frames;
}

/** The middle of the picture that cover would show in `view`, and the
 *  size to keep it at: the view's size, or the crop's if that is smaller. */
function fit(iw: number, ih: number, view: View) {
  const aspect = view.w / view.h;
  const sw = Math.min(iw, ih * aspect);
  const sh = sw / aspect;
  const w = Math.max(1, Math.round(Math.min(view.w, sw)));
  return {
    crop: { x: (iw - sw) / 2, y: (ih - sh) / 2, w: sw, h: sh },
    box: { w, h: Math.max(1, Math.round(w / aspect)) },
  };
}

/** The idle ticker draws IDLE_FPS frames a second, so source frames shorter
 *  than one tick would never show: only the first frame in each tick's slot
 *  is kept, and it lasts until the next kept one. When the kept frames would
 *  pass the memory budget, every other one goes and the slot doubles, so the
 *  whole GIF always plays, just less smoothly if it is very long. */
export async function decodeFrames(
  blob: Blob,
  view: View,
  job = { cancelled: false },
): Promise<Frames> {
  let kept: { bmp: ImageBitmap; start: number; end: number }[] = [];
  let total = 0;
  let box = { w: 1, h: 1 };
  let crop = { x: 0, y: 0, w: 1, h: 1 };
  const bitmap = (src: ImageBitmapSource) =>
    createImageBitmap(src, crop.x, crop.y, crop.w, crop.h, {
      resizeWidth: box.w,
      resizeHeight: box.h,
      resizeQuality: "high",
    });

  try {
    if ("ImageDecoder" in window && (await ImageDecoder.isTypeSupported(blob.type))) {
      // The whole file at once: from a stream, frameCount only counts the
      // frames read so far.
      const decoder = new ImageDecoder({ data: await blob.arrayBuffer(), type: blob.type });
      try {
        await decoder.completed;
        await decoder.tracks.ready;
        const count = Math.min(MAX_SOURCE_FRAMES, decoder.tracks.selectedTrack?.frameCount ?? 1);
        let slot = 1 / IDLE_FPS;
        let maxKept = Infinity;
        for (let i = 0; i < count && !job.cancelled; i++) {
          const { image } = await decoder.decode({ frameIndex: i });
          if (i === 0) {
            ({ box, crop } = fit(image.displayWidth, image.displayHeight, view));
            maxKept = Math.max(2, Math.floor(BUDGET_BYTES / (box.w * box.h * 4)));
          }
          const start = total;
          // GIF frames without a delay play at 10 fps, as browsers do.
          total += (image.duration ?? 0) / 1e6 || 0.1;
          const last = kept[kept.length - 1];
          if (!last || start >= last.start + slot - 1e-6) {
            kept.push({ bmp: await bitmap(image), start, end: total });
          } else {
            last.end = total;
          }
          image.close();
          if (kept.length > maxKept) {
            const thinned: typeof kept = [];
            for (let k = 0; k < kept.length; k += 2) {
              const next = kept[k + 1];
              next?.bmp.close();
              thinned.push({ ...kept[k], end: next ? next.end : kept[k].end });
            }
            kept = thinned;
            slot *= 2;
          }
        }
      } finally {
        decoder.close();
      }
    } else {
      // No decoder for this type: show it as a still picture.
      const first = await createImageBitmap(blob);
      ({ box, crop } = fit(first.width, first.height, view));
      kept.push({ bmp: await bitmap(first), start: 0, end: 1 });
      first.close();
      total = 1;
    }
  } catch (e) {
    kept.forEach((k) => k.bmp.close());
    throw e;
  }

  return { ...box, bitmaps: kept.map((k) => k.bmp), ends: kept.map((k) => k.end), total };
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
