// PLAN.md section 5: a quiet capsule with a small four-point spark at its
// right end. A status dot shows at
// the left only when something needs a glance, and pulses while live
// (dot 1.1 s, from the Dynamic Island Loader by su2491251 on 21st.dev).
// Driven by the shared ticker.
import { useRef, type RefObject } from "react";
import { cn } from "../lib/format";
import { useTicker, wave } from "../lib/ticker";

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

  return (
    <div className="flex h-full items-center justify-between px-[11px]">
      {tone === "rest" ? (
        <span className="size-1.5" />
      ) : (
        <span ref={dot} className={cn("size-1.5 rounded-full", DOT[tone])} />
      )}
      <Spark />
    </div>
  );
}

/** A small four-point spark, muted so it reads as a mark, not a button. */
function Spark() {
  return (
    <svg aria-hidden viewBox="0 0 10 10" className="size-2.5 text-fg-muted">
      <path
        d="M5 0.5C5.35 3.2 6.8 4.65 9.5 5C6.8 5.35 5.35 6.8 5 9.5C4.65 6.8 3.2 5.35 0.5 5C3.2 4.65 4.65 3.2 5 0.5Z"
        fill="currentColor"
      />
    </svg>
  );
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
