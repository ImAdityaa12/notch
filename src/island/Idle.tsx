// PLAN.md section 5, after the Dynamic Island Loader by su2491251 on 21st.dev:
// a status dot and three waveform bars. The dot pulses and the bars move only
// while something is live; otherwise they rest. Timings match the reference:
// dot 1.1 s, bars 0.8 s staggered by 0.15 s. Driven by the shared ticker.
import { useRef, type RefObject } from "react";
import { cn } from "../lib/format";
import { useTicker, wave } from "../lib/ticker";

/** What the dot says: live (green, pulsing), danger-live (red, pulsing: mic
 *  or camera in use), danger (red, still: battery low) or rest. */
export type Tone = "live" | "danger-live" | "danger" | "rest";

const DOT: Record<Tone, string> = {
  live: "bg-live",
  "danger-live": "bg-danger",
  danger: "bg-danger",
  rest: "bg-fg-muted",
};

export function Idle({ tone, still }: { tone: Tone; still: boolean }) {
  const live = tone === "live" || tone === "danger-live";
  const dot = useRef<HTMLSpanElement>(null);
  const bars = useRef<(HTMLSpanElement | null)[]>([]);

  useTicker(
    live && !still,
    (t) => {
      if (dot.current) dot.current.style.opacity = (0.4 + 0.6 * wave(t, 1.1)).toFixed(3);
      bars.current.forEach((el, i) => {
        if (el) el.style.transform = `scaleY(${(0.375 + 0.625 * wave(t - i * 0.15, 0.8)).toFixed(3)})`;
      });
    },
    () => {
      if (dot.current) dot.current.style.opacity = "";
      bars.current.forEach((el) => el && (el.style.transform = "scaleY(0.375)"));
    },
  );

  return (
    <div className="flex h-full items-center justify-center gap-3">
      <span ref={dot} className={cn("size-1.5 rounded-full", DOT[tone])} />
      <span className="flex h-2 items-center gap-1" aria-hidden>
        {[0, 1, 2].map((i) => (
          <span
            key={i}
            ref={(el) => {
              bars.current[i] = el;
            }}
            className="h-2 w-0.5 rounded-full bg-fg-2"
            style={{ transform: "scaleY(0.375)" }}
          />
        ))}
      </span>
    </div>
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
