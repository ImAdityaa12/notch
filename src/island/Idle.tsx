// PLAN.md section 5: a quiet capsule showing the time (after the BeUI
// Dynamic Island on 21st.dev), the user's own words, or nothing, as chosen in
// Settings. A GIF chosen there fills the pill behind the text. A status dot
// sits beside the text only when
// something needs a glance, and pulses while live
// (dot 1.1 s, from the Dynamic Island Loader by su2491251 on 21st.dev).
// Driven by the shared ticker.
import { useEffect, useRef, useState, type RefObject } from "react";
import { cn } from "../lib/format";
import { frameAt, useFrames, useIdleMedia } from "../lib/idleMedia";
import { useTicker, wave } from "../lib/ticker";
import { useIsland, type IdleText } from "../store/island";

/** Pill size when a GIF fills it: a little larger than the plain 120 × 32
 *  clock pill, so more of the picture shows. */
export const IDLE_MEDIA_SIZE = { w: 184, h: 36, r: 18 };
/** The user's own words need more room than the time. */
const IDLE_TEXT_SIZE = { w: 168, h: 32, r: 16 };

/** The idle pill's size for what it shows. */
export function idleSize(hasMedia: boolean, text: IdleText, plain: { w: number; h: number; r: number }) {
  if (hasMedia) return IDLE_MEDIA_SIZE;
  return text === "text" ? IDLE_TEXT_SIZE : plain;
}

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
  const mode = useIsland((s) => s.settings.idleText);
  const custom = useIsland((s) => s.settings.idleCustom).trim();
  const status = tone !== "rest" && (
    <span ref={dot} className={cn("size-1.5 shrink-0 rounded-full", DOT[tone])} />
  );
  const label =
    mode === "time" ? (
      <Time onPicture={!!media} />
    ) : mode === "text" && custom ? (
      <span className="truncate px-1 text-13 font-medium text-fg">{custom}</span>
    ) : null;

  if (media) {
    return (
      <div className="relative h-full w-full">
        <Backdrop blob={media} still={still} wash={!!label || !!status} />
        <div className="relative flex h-full min-w-0 items-center justify-center gap-1.5 px-4 [text-shadow:0_1px_3px_rgb(0_0_0/0.7)]">
          {status}
          {label}
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full min-w-0 items-center justify-center gap-1.5 px-3">
      {status}
      {label}
    </div>
  );
}

/** The chosen GIF filling the pill, drawn frame by frame from the idle
 *  ticker, under a soft dark wash (when there is text) so it stays readable. */
function Backdrop({ blob, still, wash }: { blob: Blob; still: boolean; wash: boolean }) {
  const { w, h } = IDLE_MEDIA_SIZE;
  const frames = useFrames(blob, w, h);
  const canvas = useRef<HTMLCanvasElement>(null);
  const shown = useRef(-1);

  const draw = (i: number) => {
    const c = canvas.current;
    if (!c || !frames || i === shown.current) return;
    const ctx = c.getContext("2d");
    const bmp = frames.bitmaps[i];
    if (!ctx || !bmp) return;
    try {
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
  return (
    <>
      <canvas
        ref={canvas}
        aria-hidden
        width={Math.round(w * dpr)}
        height={Math.round(h * dpr)}
        className={cn(
          "absolute inset-0 h-full w-full transition-opacity duration-300",
          frames ? "opacity-100" : "opacity-0",
        )}
      />
      <div
        aria-hidden
        className={cn("absolute inset-0 transition-opacity duration-300", !wash && "opacity-0")}
        style={{
          background:
            "radial-gradient(ellipse 60% 90% at 50% 50%, rgb(0 0 0 / 0.55), rgb(0 0 0 / 0.15) 70%, transparent)",
        }}
      />
    </>
  );
}

/** Hours and minutes in the user's locale, with any am/pm marker smaller and
 *  muted so the digits lead. */
function Time({ onPicture = false }: { onPicture?: boolean }) {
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
      {period && (
        <span className={cn("text-12", onPicture ? "text-fg/80" : "text-fg-muted")}>
          {period.toLowerCase()}
        </span>
      )}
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
