// PLAN.md section 6b: one indicator that slides between tabs (shared
// layoutId), arrow keys and the scroll wheel switch tabs.
import { motion } from "motion/react";
import { useRef, type KeyboardEvent, type WheelEvent } from "react";
import { cn } from "../lib/format";
import type { Tab } from "../store/island";
import { glide } from "./motion";

const LABEL: Record<Tab, string> = {
  media: "Now playing",
  timer: "Timer",
  system: "System",
};

export function TabRow({
  tabs,
  active,
  onChange,
}: {
  tabs: Tab[];
  active: Tab;
  onChange: (tab: Tab) => void;
}) {
  const lastWheel = useRef(0);

  const step = (delta: number) => {
    const i = tabs.indexOf(active) + delta;
    if (i >= 0 && i < tabs.length) onChange(tabs[i]);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowRight") step(1);
    if (e.key === "ArrowLeft") step(-1);
  };

  const onWheel = (e: WheelEvent) => {
    const now = Date.now();
    if (now - lastWheel.current < 220 || Math.abs(e.deltaY) < 4) return;
    lastWheel.current = now;
    step(e.deltaY > 0 ? 1 : -1);
  };

  return (
    <div role="tablist" className="flex items-center gap-1" onKeyDown={onKeyDown} onWheel={onWheel}>
      {tabs.map((t) => {
        const selected = t === active;
        return (
          <button
            key={t}
            type="button"
            role="tab"
            aria-selected={selected}
            tabIndex={selected ? 0 : -1}
            onClick={() => onChange(t)}
            className={cn(
              "relative h-7 rounded-lg px-3 text-13 transition-colors duration-150 ease-out",
              selected ? "text-fg" : "text-fg-2 hover:text-fg",
            )}
          >
            {selected && (
              <motion.span
                layoutId="tab-indicator"
                transition={glide}
                className="absolute inset-0 rounded-lg bg-raised-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]"
              />
            )}
            <span className="relative">{LABEL[t]}</span>
          </button>
        );
      })}
    </div>
  );
}
