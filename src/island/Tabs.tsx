// PLAN.md section 6b: one indicator that slides between tabs (shared
// layoutId), arrow keys and the scroll wheel switch tabs. With five modules
// the row would not fit as text, so tabs are icons and only the active one
// shows its name. Icons magnify under the cursor like the dock below.
import { Activity, Bell, Clipboard, House, Layers, SlidersHorizontal, Timer } from "lucide-react";
import { AnimatePresence, motion, useMotionValue, type MotionValue } from "motion/react";
import { useRef, type KeyboardEvent, type WheelEvent } from "react";
import { cn } from "../lib/format";
import { unseen, useIsland, type Tab } from "../store/island";
import { useMagnify } from "./Dock";
import { ease, glide } from "./motion";

/** How much a hovered tab icon grows, and how far the effect reaches. */
const MAGNIFY = 1.4;
const REACH = 72;

const LABEL: Record<Tab, string> = {
  home: "Home",
  notifications: "Notifications",
  stats: "Stats",
  timer: "Timer",
  shelf: "Shelf",
  clipboard: "Clipboard",
  system: "System",
};

const ICON: Record<Tab, typeof House> = {
  home: House,
  notifications: Bell,
  stats: Activity,
  timer: Timer,
  shelf: Layers,
  clipboard: Clipboard,
  system: SlidersHorizontal,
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
  const fresh = useIsland(unseen);
  const mouseX = useMotionValue(Infinity);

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
    <div
      role="tablist"
      className="flex items-center gap-0.5"
      onKeyDown={onKeyDown}
      onWheel={onWheel}
      onMouseMove={(e) => mouseX.set(e.clientX)}
      onMouseLeave={() => mouseX.set(Infinity)}
    >
      {tabs.map((t) => (
        <TabButton
          key={t}
          tab={t}
          selected={t === active}
          dot={t === "notifications" && fresh > 0}
          mouseX={mouseX}
          onClick={() => onChange(t)}
        />
      ))}
    </div>
  );
}

function TabButton({
  tab: t,
  selected,
  dot,
  mouseX,
  onClick,
}: {
  tab: Tab;
  selected: boolean;
  dot: boolean;
  mouseX: MotionValue<number>;
  onClick: () => void;
}) {
  const ref = useRef<HTMLSpanElement>(null);
  const scale = useMagnify(ref, mouseX, 1, MAGNIFY, REACH);
  const Icon = ICON[t];
  return (
    <motion.button
      layout="position"
      transition={glide}
      type="button"
      role="tab"
      aria-selected={selected}
      aria-label={LABEL[t]}
      title={LABEL[t]}
      tabIndex={selected ? 0 : -1}
      onClick={onClick}
      whileTap={{ scale: 0.92 }}
      className={cn(
        "relative flex h-7 items-center rounded-lg px-2 text-13 transition-colors duration-150 ease-out",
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
      <motion.span ref={ref} className="relative shrink-0" style={{ scale }}>
        <Icon size={16} strokeWidth={1.5} />
        {dot && !selected && (
          <span className="absolute -top-0.5 -right-0.5 size-1.5 rounded-full bg-danger" />
        )}
      </motion.span>
      <AnimatePresence initial={false}>
        {selected && (
          <motion.span
            className="relative overflow-hidden whitespace-nowrap"
            initial={{ width: 0, opacity: 0 }}
            animate={{
              width: "auto",
              opacity: 1,
              transition: { ...glide, opacity: { duration: 0.2, delay: 0.06, ease } },
            }}
            exit={{ width: 0, opacity: 0, transition: { ...glide, opacity: { duration: 0.1, ease } } }}
          >
            <span className="pl-1.5">{LABEL[t]}</span>
          </motion.span>
        )}
      </AnimatePresence>
    </motion.button>
  );
}
