// A macOS-style magnifying dock, after ibelick's Dock in Motion Primitives
// (https://21st.dev/@ibelick/components/dock): each item grows with the
// cursor's distance from its center through a spring, and shows its label
// above while hovered.
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useSpring,
  useTransform,
  type MotionValue,
  type SpringOptions,
} from "motion/react";
import {
  createContext,
  useContext,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from "react";
import { cn } from "../lib/format";

const BASE = 36;
const MAGNIFIED = 52;
/** How far (px) from an item's center the cursor still grows it. */
const DISTANCE = 120;
const SPRING: SpringOptions = { mass: 0.1, stiffness: 160, damping: 13 };

/** Grow from `from` to `to` as the cursor (`mouseX`, client px) nears the
 *  element's center, through a spring. Shared by the dock and the tab row. */
export function useMagnify(
  ref: RefObject<HTMLElement | null>,
  mouseX: MotionValue<number>,
  from: number,
  to: number,
  distance = DISTANCE,
) {
  const d = useTransform(mouseX, (x) => {
    const r = ref.current?.getBoundingClientRect();
    return r ? x - r.left - r.width / 2 : Infinity;
  });
  return useSpring(useTransform(d, [-distance, 0, distance], [from, to, from]), SPRING);
}

const DockContext = createContext<{ mouseX: MotionValue<number> } | null>(null);

export function Dock({ children, className }: { children: ReactNode; className?: string }) {
  const mouseX = useMotionValue(Infinity);
  return (
    // Tall enough for a magnified item, so growing never shifts the panel.
    <div className="flex items-end justify-center" style={{ height: MAGNIFIED + 16 }}>
      <motion.div
        onMouseMove={(e) => mouseX.set(e.clientX)}
        onMouseLeave={() => mouseX.set(Infinity)}
        role="toolbar"
        aria-label="Quick apps"
        className={cn(
          "flex items-end gap-1.5 rounded-[20px] bg-raised px-2 pb-2 shadow-[inset_0_0_0_1px_var(--color-hairline),inset_0_1px_0_rgb(255_255_255/0.08)]",
          className,
        )}
        style={{ height: BASE + 16, paddingTop: 8 }}
      >
        <DockContext.Provider value={{ mouseX }}>{children}</DockContext.Provider>
      </motion.div>
    </div>
  );
}

export function DockItem({
  label,
  onClick,
  children,
  disabled,
  badge,
  running,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
  disabled?: boolean;
  /** A red dot at the top right: the app has notifications. */
  badge?: boolean;
  /** A dot under the item: the app has a window open. */
  running?: boolean;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const ctx = useContext(DockContext);
  const fallback = useMotionValue(Infinity);
  const mouseX = ctx?.mouseX ?? fallback;
  const [hovered, setHovered] = useState(false);

  const size = useMagnify(ref, mouseX, BASE, MAGNIFIED);

  return (
    <motion.button
      ref={ref}
      type="button"
      aria-label={[label, running && "open", badge && "has notifications"].filter(Boolean).join(", ")}
      disabled={disabled}
      onClick={onClick}
      onHoverStart={() => setHovered(true)}
      onHoverEnd={() => setHovered(false)}
      onFocus={() => setHovered(true)}
      onBlur={() => setHovered(false)}
      whileTap={{ scale: 0.9 }}
      style={{ width: size, height: size }}
      className="relative flex shrink-0 items-center justify-center rounded-[12px] disabled:opacity-40"
    >
      <AnimatePresence>
        {hovered && (
          <motion.span
            initial={{ opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: -8, transition: { duration: 0.18 } }}
            exit={{ opacity: 0, transition: { duration: 0.06 } }}
            className="pointer-events-none absolute bottom-full left-1/2 z-20 -translate-x-1/2 rounded-md bg-raised-3 px-2 py-0.5 text-12 whitespace-nowrap text-fg shadow-[inset_0_0_0_1px_var(--color-hairline)]"
          >
            {label}
          </motion.span>
        )}
      </AnimatePresence>
      {children}
      <AnimatePresence>
        {badge && (
          <motion.span
            key="badge"
            aria-hidden
            initial={{ opacity: 0, scale: 0.4 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.4 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="pointer-events-none absolute -top-0.5 -right-0.5 size-2.5 rounded-full bg-danger shadow-[0_0_0_2px_var(--color-raised)]"
          />
        )}
        {running && (
          <motion.span
            key="running"
            aria-hidden
            initial={{ opacity: 0, scale: 0.4 }}
            animate={{ opacity: 1, scale: 1 }}
            exit={{ opacity: 0, scale: 0.4 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="pointer-events-none absolute -bottom-[5px] left-1/2 -ml-0.5 size-1 rounded-full bg-fg-2"
          />
        )}
      </AnimatePresence>
    </motion.button>
  );
}

/** A thin upright line between groups of items. */
export function DockDivider() {
  return <span aria-hidden className="mb-1 h-8 w-px shrink-0 self-center bg-hairline" />;
}
