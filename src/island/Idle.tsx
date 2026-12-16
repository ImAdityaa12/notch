// PLAN.md section 5: a quiet capsule showing the time (after the BeUI
// Dynamic Island on 21st.dev). A status dot sits beside the time only when
// something needs a glance, and pulses while live
// (dot 1.1 s, from the Dynamic Island Loader by su2491251 on 21st.dev).
// Driven by the shared ticker.
import { useEffect, useRef, useState, type RefObject } from "react";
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
    <div className="flex h-full items-center justify-center gap-1.5">
      {tone !== "rest" && (
        <span ref={dot} className={cn("size-1.5 shrink-0 rounded-full", DOT[tone])} />
      )}
      <Time />
    </div>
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
