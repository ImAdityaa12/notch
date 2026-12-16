// PLAN.md section 5: a quiet capsule showing the time (after the BeUI
// Dynamic Island on 21st.dev), with the user's own GIF in a tile at the left
// when one is chosen in Settings. A status dot sits beside the time only when
// something needs a glance, and pulses while live
// (dot 1.1 s, from the Dynamic Island Loader by su2491251 on 21st.dev).
// Driven by the shared ticker.
import { useEffect, useRef, useState, type RefObject } from "react";
import { cn } from "../lib/format";
import { frameAt, useFrames, useIdleMedia } from "../lib/idleMedia";
import { useTicker, wave } from "../lib/ticker";

/** Pill width when a GIF is shown (the plain clock pill is 120). */
export const IDLE_MEDIA_W = 160;
/** The GIF tile sits this far in from the pill's edge, so its corners follow
 *  the pill's curve (pill radius 16 − inset 4 = tile radius 12). */
const TILE_INSET = 4;
const TILE_H = 32 - TILE_INSET * 2;
const TILE_MAX_W = 56;

/** What the dot says: live (green, pulsing), danger-live (red, pulsing: mic
 *  or camera in use), danger (red, still: battery low) or rest (no dot). */
export type Tone = "live" | "danger-live" | "danger" | "rest";

const DOT: Record<Exclude<Tone, "rest">, string> = {
  live: "bg-live shadow-[0_0_6px_var(--color-live)]",
  "danger-live": "bg-danger shadow-[0_0_6px_var(--color-danger)]",
  danger: "bg-danger",
};

export function Idle({ tone, still }: { tone: Tone; still: boolean }) {
  const live = tone === "live" || tone === "danger-live";
  const dot = useRef<HTMLSpanElement>(null);

  useTicker(
    live && !still,
    (t) => {
      if (dot.current) dot.current.style.opacity = (0.35 + 0.65 * wave(t, 1.1)).toFixed(3);
    },
    () => {
      if (dot.current) dot.current.style.opacity = "";
    },
  );

  const media = useIdleMedia();
  const status = tone !== "rest" && (
    <span ref={dot} className={cn("size-1.5 shrink-0 rounded-full", DOT[tone])} />
  );

  if (media) {
    return (
      <div className="flex h-full items-center" style={{ padding: TILE_INSET }}>
        <Tile blob={media} still={still} />
        <div className="flex flex-1 items-center justify-center gap-1.5">
          {status}
          <Time />
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full items-center justify-center gap-1.5">
      {status}
      <Time />
    </div>
  );
}

/** The chosen GIF, drawn frame by frame from the idle ticker. */
function Tile({ blob, still }: { blob: Blob; still: boolean }) {
  const frames = useFrames(blob, TILE_H, TILE_MAX_W);
  const canvas = useRef<HTMLCanvasElement>(null);
  const shown = useRef(-1);

  const draw = (i: number) => {
    const c = canvas.current;
    if (!c || !frames || i === shown.current) return;
    const ctx = c.getContext("2d");
    const bmp = frames.bitmaps[i];
    if (!ctx || !bmp) return;
    try {
      ctx.clearRect(0, 0, c.width, c.height);
      ctx.drawImage(bmp, 0, 0, c.width, c.height);
      shown.current = i;
    } catch {
      // The frames were just replaced; the next tick draws the new ones.
    }
  };

  useEffect(() => {
    shown.current = -1;
    draw(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [frames]);

  useTicker(
    !still && !!frames && frames.bitmaps.length > 1,
    (t) => frames && draw(frameAt(frames, t)),
    () => draw(0),
  );

  const dpr = window.devicePixelRatio || 1;
  const w = frames?.w ?? (TILE_H * 16) / 9;
  const h = frames?.h ?? TILE_H;
  return (
    <canvas
      ref={canvas}
      aria-hidden
      width={Math.round(w * dpr)}
      height={Math.round(h * dpr)}
      className={cn("shrink-0 rounded-[12px]", !frames && "bg-raised")}
      style={{ width: w, height: h }}
    />
  );
}

/** Hours and minutes in the user's locale, with any am/pm marker smaller and
 *  muted so the digits lead. */
function Time() {
  const now = useMinute();
  const parts = new Intl.DateTimeFormat([], { hour: "numeric", minute: "2-digit" }).formatToParts(
    now,
  );
  const digits = parts
    .filter((p) => p.type !== "dayPeriod")
    .map((p) => p.value)
    .join("")
    .trim();
  const period = parts.find((p) => p.type === "dayPeriod")?.value;
  return (
    <span className="flex items-baseline gap-1 whitespace-nowrap tabular">
      <span className="text-13 font-medium text-fg">{digits}</span>
      {period && <span className="text-12 text-fg-muted">{period.toLowerCase()}</span>}
    </span>
  );
}

/** The current time, updated right as each minute turns. */
function useMinute() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let id = 0;
    const tick = () => {
      const d = new Date();
      setNow(d);
      id = window.setTimeout(tick, 60_000 - (d.getSeconds() * 1000 + d.getMilliseconds()) + 50);
    };
    tick();
    return () => clearTimeout(id);
  }, []);
  return now;
}

/** The pill's slow breath, on the island's background layer: a wider,
 *  quicker breath while live (the reference's 80 → 110 px over 2.2 s), and a
 *  calm one otherwise. */
export function useBreath(el: RefObject<HTMLDivElement | null>, active: boolean, live: boolean) {
  const [amp, period] = live ? [0.12, 2.2] : [0.06, 3.2];
  useTicker(
    active,
    (t) => {
      if (el.current) el.current.style.transform = `scaleX(${(1 + amp * wave(t, period)).toFixed(4)})`;
    },
    () => {
      if (el.current) el.current.style.transform = "";
    },
  );
}
