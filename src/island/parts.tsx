// Small moving parts that both windows are made of.
import { AnimatePresence, motion } from "motion/react";
import type { ComponentProps, ReactNode } from "react";
import { cn } from "../lib/format";
import { useIsland } from "../store/island";
import { GlassFill } from "./Glass";
import { drawn, fill, fold, glide, jump, roll } from "./motion";

/** A line of a list that opens and closes. Inside an AnimatePresence. */
export function Fold({ className, ...rest }: ComponentProps<typeof motion.li>) {
  return <motion.li variants={fold} initial="closed" animate="open" exit="closed" className={cn("overflow-hidden", className)} {...rest} />;
}

/** The same for anything else that comes and goes. */
export function Unfold({ show, className, children }: { show: boolean; className?: string; children: ReactNode }) {
  return (
    <AnimatePresence initial={false}>
      {show && (
        <motion.div variants={fold} initial="closed" animate="open" exit="closed" className={cn("shrink-0 overflow-hidden", className)}>
          {children}
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/** Words that roll over when they change. */
export function Roll({ children, className }: { children: string; className?: string }) {
  return (
    <span className={cn("relative inline-flex overflow-hidden whitespace-nowrap", className)}>
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.span key={children} variants={roll} initial="enter" animate="center" exit="exit">
          {children}
        </motion.span>
      </AnimatePresence>
    </span>
  );
}

/** The round box that ticks something off. */
export function Tick({ done, label, size = 18, onChange }: { done: boolean; label: string; size?: number; onChange: () => void }) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={done}
      aria-label={label}
      onClick={onChange}
      className="group/tick grid size-8 shrink-0 place-items-center rounded-full"
    >
      <motion.span
        initial={false}
        animate={done ? jump : { scale: 1 }}
        transition={{ duration: 0.4 }}
        style={{ width: size, height: size }}
        className="relative grid place-items-center rounded-full text-island shadow-[inset_0_0_0_1.5px_var(--color-fg-muted)] group-hover/tick:shadow-[inset_0_0_0_1.5px_var(--color-fg)]"
      >
        <motion.span aria-hidden initial={false} animate={{ scale: done ? 1 : 0 }} transition={fill} className="absolute inset-0 rounded-full bg-fg" />
        <svg viewBox="0 0 12 12" width={size * 0.66} height={size * 0.66} fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" className="relative" aria-hidden>
          <motion.path d="M2.5 6.5 5 9l4.5-6" initial={false} animate={{ pathLength: done ? 1 : 0, opacity: done ? 1 : 0 }} transition={done ? drawn : { duration: 0.12 }} />
        </svg>
      </motion.span>
    </button>
  );
}

/** Words with a line that is drawn through them once they are done. */
export function Struck({ done, children }: { done: boolean; children: ReactNode }) {
  return (
    <span
      className={cn(
        "bg-[linear-gradient(currentColor,currentColor)] bg-[position:0_54%] bg-no-repeat transition-[background-size,color] ease-out",
        done ? "bg-[length:100%_1px] text-fg-muted duration-250" : "bg-[length:0%_1px] text-fg duration-150",
      )}
    >
      {children}
    </span>
  );
}

/** How much of the day is done. */
export function DayRing({ done, all, size = 20 }: { done: number; all: number; size?: number }) {
  const stroke = 2.25;
  const r = (size - stroke) / 2;
  const at = { cx: size / 2, cy: size / 2, r, fill: "none", strokeWidth: stroke };
  return (
    <svg width={size} height={size} className="-rotate-90" role="img" aria-label={`${done} of ${all} done`}>
      <circle {...at} stroke="var(--color-raised-3)" />
      <motion.circle {...at} stroke="var(--color-fg)" strokeLinecap="round" initial={{ pathLength: 0 }} animate={{ pathLength: all ? done / all : 0, opacity: done ? 1 : 0 }} transition={{ ...glide, visualDuration: 0.6 }} />
    </svg>
  );
}

/** What lies under a panel that floats above others: the island's own fill, and
 *  a little light so that it stands out. Its parent has a position. */
export function Surface({ lift = "bg-raised" }: { lift?: string }) {
  const glass = useIsland((s) => s.settings.theme === "glass");
  return (
    <span aria-hidden className="absolute inset-0 overflow-hidden rounded-[inherit]">
      <GlassFill on={glass} />
      <span className={cn("absolute inset-0 rounded-[inherit]", lift)} />
    </span>
  );
}
