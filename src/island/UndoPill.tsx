// The pill that holds a clean back for a moment, after Spectrum UI's Undo
// Pill by arihantcodes (https://21st.dev/@arihantcodes_1f7b8c4d/components/undo-pill):
// it springs in from below, drains a ring while counting the seconds down,
// pauses while hovered or focused, and Undo (or Escape) takes it back with
// a quick bounce. Honors reduced motion and announces itself politely.
//
// Changes for the island: the countdown's deadline is kept by the caller
// (the store), so it keeps running when the island closes; this only
// draws it. Colors are the island's raised surface, and the ring is a
// little larger so its figure can use the 12px type size.
import { AnimatePresence, motion, useMotionValue, useReducedMotion, type Variants } from "motion/react";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { cn } from "../lib/format";

const RING_SIZE = 22;
const RING_RADIUS = 9;
const RING_CENTER = RING_SIZE / 2;
const RING_CIRCUMFERENCE = 2 * Math.PI * RING_RADIUS;

const ENTRANCE_SPRING = { type: "spring", stiffness: 500, damping: 30 } as const;

type ExitReason = "undo" | "expire";

export function UndoPill({
  open,
  label,
  durationMs,
  endsAt,
  remainingMs,
  onUndo,
  onHold,
  undoLabel = "Undo",
  className,
}: {
  open: boolean;
  label: string;
  durationMs: number;
  /** When the countdown ends; null while it is held. */
  endsAt: number | null;
  /** Time left while held. */
  remainingMs: number;
  onUndo: () => void;
  /** The pointer or focus arrived on the pill (true) or left it. */
  onHold?: (on: boolean) => void;
  undoLabel?: string;
  className?: string;
}) {
  const reduced = useReducedMotion();
  const left = () => (endsAt === null ? remainingMs : Math.max(0, endsAt - Date.now()));
  const [seconds, setSeconds] = useState(() => Math.ceil(left() / 1000));
  const [exitReason, setExitReason] = useState<ExitReason>("expire");
  const ringOffset = useMotionValue(RING_CIRCUMFERENCE * (1 - left() / durationMs));
  const hovered = useRef(false);
  const focused = useRef(false);

  // Draw the ring from the deadline without a render every frame.
  useEffect(() => {
    if (!open) return;
    setExitReason("expire");
    let raf = 0;
    const tick = () => {
      const ms = left();
      ringOffset.set(RING_CIRCUMFERENCE * Math.min(1, 1 - ms / durationMs));
      const s = Math.ceil(ms / 1000);
      setSeconds((prev) => (prev === s ? prev : s));
      if (endsAt !== null && ms > 0) raf = requestAnimationFrame(tick);
    };
    tick();
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, endsAt, remainingMs, durationMs]);

  const held = endsAt === null;
  const sync = () => onHold?.(hovered.current || focused.current);

  const undo = () => {
    setExitReason("undo");
    onUndo();
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    undo();
  };

  const variants: Variants = {
    hidden: reduced ? { opacity: 0 } : { opacity: 0, y: 16, scale: 0.95 },
    visible: reduced
      ? { opacity: 1, transition: { duration: 0.2 } }
      : { opacity: 1, y: 0, scale: 1, transition: ENTRANCE_SPRING },
    exit: (reason: ExitReason) =>
      reduced
        ? { opacity: 0, transition: { duration: 0.15 } }
        : reason === "undo"
          ? {
              opacity: [1, 1, 0],
              scale: [1, 1.04, 0.9],
              transition: { duration: 0.3, times: [0, 0.4, 1], ease: "easeIn" },
            }
          : { opacity: 0, scale: 0.9, y: 8, transition: { duration: 0.25, ease: "easeIn" } },
  };

  return (
    <AnimatePresence custom={exitReason}>
      {open && (
        <motion.div
          role="status"
          aria-live="polite"
          variants={variants}
          initial="hidden"
          animate="visible"
          exit="exit"
          custom={exitReason}
          onPointerEnter={() => {
            hovered.current = true;
            sync();
          }}
          onPointerLeave={() => {
            hovered.current = false;
            sync();
          }}
          onFocus={() => {
            focused.current = true;
            sync();
          }}
          onBlur={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node)) {
              focused.current = false;
              sync();
            }
          }}
          onKeyDown={onKeyDown}
          className={cn(
            "inline-flex items-center gap-2.5 rounded-full bg-raised-2 py-1.5 pr-2 pl-1.5 text-13 text-fg select-none",
            "shadow-[inset_0_0_0_1px_var(--color-hairline)]",
            className,
          )}
        >
          <span
            aria-hidden="true"
            className="relative inline-flex shrink-0 items-center justify-center"
            style={{ width: RING_SIZE, height: RING_SIZE }}
          >
            <svg viewBox={`0 0 ${RING_SIZE} ${RING_SIZE}`} width={RING_SIZE} height={RING_SIZE} className="-rotate-90">
              <circle
                cx={RING_CENTER}
                cy={RING_CENTER}
                r={RING_RADIUS}
                fill="none"
                strokeWidth={2}
                className="transition-[stroke] duration-200"
                // A brighter track says the countdown is held.
                style={{
                  stroke: held
                    ? "color-mix(in oklab, var(--color-fg) 45%, transparent)"
                    : "color-mix(in oklab, var(--color-fg-muted) 50%, transparent)",
                }}
              />
              <motion.circle
                cx={RING_CENTER}
                cy={RING_CENTER}
                r={RING_RADIUS}
                fill="none"
                strokeWidth={2}
                strokeLinecap="round"
                strokeDasharray={RING_CIRCUMFERENCE}
                style={{ strokeDashoffset: ringOffset, stroke: "var(--color-fg)" }}
              />
            </svg>
            <span className="absolute inset-0 flex items-center justify-center font-mono text-12 leading-none tabular">
              <AnimatePresence mode="popLayout" initial={false}>
                <motion.span
                  key={seconds}
                  className="inline-block"
                  initial={reduced ? { opacity: 0 } : { opacity: 0, y: -5 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={reduced ? { opacity: 0 } : { opacity: 0, y: 5 }}
                  transition={{ duration: reduced ? 0 : 0.15, ease: "easeOut" }}
                >
                  {seconds}
                </motion.span>
              </AnimatePresence>
            </span>
          </span>

          <span className="whitespace-nowrap">{label}</span>

          <span aria-hidden="true" className="size-1 shrink-0 rounded-full bg-fg-muted/50" />

          <button
            type="button"
            onClick={undo}
            aria-label={`${label}, undo`}
            className={cn(
              "-my-1 rounded-full px-2 py-1 font-medium underline-offset-2 transition-colors duration-150",
              "hover:bg-raised-3 hover:underline active:bg-raised-3",
            )}
          >
            {undoLabel}
          </button>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
