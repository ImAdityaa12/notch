// The tab switcher, built as the Dock from Motion Primitives by ibelick
// (https://21st.dev/@ibelick/components/dock): round items in a rounded bar
// grow with the cursor's distance through a spring, each icon fills half
// its item, and the hovered item shows its name. Arrow keys and the scroll
// wheel still switch tabs (PLAN.md section 6b).
//
// Changes for the island header: sizes are scaled down, the name shows
// below the item (above it is the edge of the island), and a dot under the
// active tab slides between tabs, as under open apps in a macOS dock.
import { Activity, AudioLines, Bell, CalendarCheck, Clipboard, House, Layers, Mail, SlidersHorizontal } from "lucide-react";
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useSpring,
  useTransform,
  type MotionValue,
  type SpringOptions,
} from "motion/react";
import { useRef, useState, type KeyboardEvent, type WheelEvent } from "react";
import { cn } from "../lib/format";
import { soonEvent, unreadMail, unseen, useIsland, type Tab } from "../store/island";
import { glide } from "./motion";

const LABEL: Record<Tab, string> = {
  home: "Home",
  today: "Today",
  notifications: "Notifications",
  stats: "Stats",
  mail: "Mail",
  shelf: "Shelf",
  clipboard: "Clipboard",
  dictation: "Dictation",
  system: "System",
};

const ICON: Record<Tab, typeof House> = {
  home: House,
  today: CalendarCheck,
  notifications: Bell,
  stats: Activity,
  mail: Mail,
  shelf: Layers,
  clipboard: Clipboard,
  dictation: AudioLines,
  system: SlidersHorizontal,
};

/** The original's 40 / 80 / 150 / 64 and gap-4 px-4, scaled to the header. */
const ITEM = 28;
const MAGNIFICATION = 40;
const DISTANCE = 84;
const PANEL_HEIGHT = 40;
const SPRING: SpringOptions = { mass: 0.1, stiffness: 150, damping: 12 };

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
  const unread = useIsland(unreadMail);
  const soon = useIsland((s) => soonEvent(s) !== null);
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
    <motion.div
      role="tablist"
      aria-label="Tabs"
      onKeyDown={onKeyDown}
      onWheel={onWheel}
      onMouseMove={(e) => mouseX.set(e.clientX)}
      onMouseLeave={() => mouseX.set(Infinity)}
      className={cn(
        "flex w-fit shrink-0 items-end rounded-2xl bg-raised px-2 pb-1.5",
        // Nine of them, and the buttons beside them, just fit.
        tabs.length > 8 ? "gap-1" : "gap-1.5",
      )}
      style={{ height: PANEL_HEIGHT }}
    >
      {tabs.map((t) => (
        <TabItem
          key={t}
          tab={t}
          selected={t === active}
          dot={(t === "notifications" && fresh > 0) || (t === "mail" && unread > 0) || (t === "today" && soon)}
          mouseX={mouseX}
          onClick={() => onChange(t)}
        />
      ))}
    </motion.div>
  );
}

function TabItem({
  tab,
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
  const ref = useRef<HTMLButtonElement>(null);
  const [hovered, setHovered] = useState(false);

  const distance = useTransform(mouseX, (x) => {
    const r = ref.current?.getBoundingClientRect() ?? { x: 0, width: 0 };
    return x - r.x - r.width / 2;
  });
  const width = useSpring(
    useTransform(distance, [-DISTANCE, 0, DISTANCE], [ITEM, MAGNIFICATION, ITEM]),
    SPRING,
  );
  const iconWidth = useTransform(width, (w) => w / 2);
  const Icon = ICON[tab];

  return (
    <motion.button
      ref={ref}
      type="button"
      role="tab"
      aria-selected={selected}
      aria-label={LABEL[tab]}
      tabIndex={selected ? 0 : -1}
      onClick={onClick}
      onHoverStart={() => setHovered(true)}
      onHoverEnd={() => setHovered(false)}
      onFocus={() => setHovered(true)}
      onBlur={() => setHovered(false)}
      style={{ width }}
      className={cn(
        "relative inline-flex aspect-square shrink-0 items-center justify-center rounded-full transition-colors duration-150",
        selected ? "bg-raised-3 text-fg" : "bg-raised-2 text-fg-2 hover:text-fg",
      )}
    >
      <AnimatePresence>
        {hovered && (
          <motion.div
            initial={{ opacity: 0, y: 0 }}
            animate={{ opacity: 1, y: 10 }}
            exit={{ opacity: 0, y: 0 }}
            transition={{ duration: 0.2 }}
            role="tooltip"
            style={{ x: "-50%" }}
            className="pointer-events-none absolute top-full left-1/2 z-30 mt-1.5 w-fit rounded-md border border-hairline bg-raised-3 px-2 py-0.5 text-12 whitespace-pre text-fg"
          >
            {LABEL[tab]}
          </motion.div>
        )}
      </AnimatePresence>
      <motion.div style={{ width: iconWidth }} className="flex aspect-square items-center justify-center">
        <Icon className="size-full" strokeWidth={1.75} />
      </motion.div>
      {dot && !selected && (
        <span className="absolute top-0.5 right-0.5 size-1.5 rounded-full bg-danger" />
      )}
      {selected && (
        <motion.span
          layoutId="tab-dot"
          transition={glide}
          className="absolute -bottom-1 left-1/2 size-1 -translate-x-1/2 rounded-full bg-fg"
        />
      )}
    </motion.button>
  );
}
