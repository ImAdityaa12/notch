// The cleanup progress bar, after Ruixen UI's Progressive Flux Loader
// (https://21st.dev/@ruixen.ui/components/progressive-flux-loader): a
// glowing flux fill with a white sheen gliding over it, and a label above
// that flies in letter by letter each time it changes.
//
// Changes for the island: the flux runs in the live green (cleaning is
// live) instead of blue and cyan, the glow is softer, the label is the item
// being cleaned at 13px instead of a fixed set of phases, and with no value
// it sweeps on its own (the original's uncontrolled loop) through Motion
// instead of a React render every frame.
import { AnimatePresence, motion, useReducedMotion, type Transition } from "motion/react";
import { cn } from "../lib/format";

const FLUX_FROM = "var(--flux-from, color-mix(in oklab, var(--color-live) 78%, #000))";
const FLUX_TO = "var(--flux-to, color-mix(in oklab, var(--color-live) 55%, #fff))";
const FLUX_MID = `color-mix(in oklab, ${FLUX_FROM}, ${FLUX_TO})`;

const GRADIENT = `linear-gradient(90deg, ${FLUX_FROM} 0%, ${FLUX_MID} 35%, ${FLUX_TO} 55%, ${FLUX_MID} 78%, ${FLUX_FROM} 100%)`;

/** A colored glow from the flux palette, a white top-edge highlight and a
 *  deep inset for depth (the original's, at about half the glow). */
const BAR_SHADOW = `0 0 10px color-mix(in oklab, ${FLUX_FROM} 35%, transparent), 0 0 18px color-mix(in oklab, ${FLUX_TO} 18%, transparent), inset 0 1px 0 rgb(255 255 255 / 0.45), inset 0 -1px 2px rgb(0 40 20 / 0.35)`;

const SHEEN = "linear-gradient(90deg, transparent 0%, rgb(255 255 255 / 0.55) 50%, transparent 100%)";

const Z_TRANSITION: Transition = { duration: 0.9, ease: [0.22, 1, 0.36, 1] };
const LETTER: Transition = { duration: 0.45, ease: [0.22, 1, 0.36, 1] };

/** The label is decorative: the progress bar carries the spoken value. */
function FluxLabel({ label, reduced, className }: { label: string; reduced: boolean; className?: string }) {
  const base = cn(
    "absolute inset-0 flex items-center justify-center text-center text-13 text-fg-2 whitespace-nowrap",
    className,
  );
  if (reduced) {
    return (
      <div aria-hidden className={base}>
        {label}
      </div>
    );
  }
  return (
    <AnimatePresence mode="wait">
      <motion.div
        key={label}
        aria-hidden
        className={base}
        style={{ transformStyle: "preserve-3d" }}
        initial={{ opacity: 0, z: -380, scale: 0.65, filter: "blur(14px)" }}
        animate={{
          opacity: [0, 1, 1, 1],
          z: [-380, 60, -8, 0],
          scale: [0.65, 1.08, 0.985, 1],
          filter: ["blur(14px)", "blur(0px)", "blur(0px)", "blur(0px)"],
          transitionEnd: { filter: "none" },
        }}
        exit={{
          opacity: 0,
          z: 220,
          scale: 1.35,
          filter: "blur(10px)",
          transition: { duration: 0.45, ease: [0.7, 0, 0.84, 0] },
        }}
        transition={Z_TRANSITION}
      >
        <span className="inline-flex">
          {label.split("").map((char, i) => (
            <motion.span
              key={`${label}-${i}`}
              className="inline-block"
              initial={{ opacity: 0, y: 12, filter: "blur(8px)" }}
              animate={{ opacity: 1, y: 0, filter: "blur(0px)", transitionEnd: { filter: "none" } }}
              transition={{ ...LETTER, delay: 0.18 + Math.min(i, 24) * 0.035 }}
            >
              {char === " " ? " " : char}
            </motion.span>
          ))}
        </span>
      </motion.div>
    </AnimatePresence>
  );
}

export function FluxBar({
  value,
  label,
  ariaLabel = "Cleaning",
  showLabel = true,
  className,
  barClassName,
}: {
  /** 0 to 100. Leave out for a sweep that runs on its own (measuring). */
  value?: number;
  /** Shown above the bar; flies in again whenever it changes. */
  label?: string;
  ariaLabel?: string;
  showLabel?: boolean;
  className?: string;
  barClassName?: string;
}) {
  const reduced = !!useReducedMotion();
  const controlled = typeof value === "number";
  const current = controlled && Number.isFinite(value) ? Math.min(100, Math.max(0, value)) : 0;
  const rounded = Math.round(current);

  return (
    <div className={cn("flex w-full flex-col items-center gap-2", className)}>
      {showLabel && (
        <div className="relative h-5 w-full select-none" style={reduced ? undefined : { perspective: "1000px" }}>
          <FluxLabel label={label ?? ""} reduced={reduced} />
        </div>
      )}
      <div
        className={cn(
          "relative h-2.5 w-full overflow-hidden rounded-full bg-raised-2 shadow-[inset_0_2px_3px_rgb(0_0_0/0.45),inset_0_-1px_2px_rgb(255_255_255/0.05)]",
          barClassName,
        )}
        role="progressbar"
        aria-label={ariaLabel}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={controlled ? rounded : undefined}
        aria-valuetext={controlled ? (label ? `${rounded}%, ${label}` : `${rounded}%`) : label}
      >
        <motion.div
          className="relative h-full rounded-full"
          style={{ background: GRADIENT, boxShadow: BAR_SHADOW }}
          initial={controlled ? false : { width: "0%" }}
          animate={
            controlled
              ? { width: `${current}%` }
              : reduced
                ? { width: "40%" }
                : { width: ["0%", "100%"] }
          }
          transition={
            controlled
              ? reduced
                ? { duration: 0 }
                : { duration: 0.55, ease: [0.22, 1, 0.36, 1] }
              : reduced
                ? { duration: 0 }
                : { duration: 2.4, ease: [0.22, 1, 0.36, 1], repeat: Infinity, repeatDelay: 0.7 }
          }
        >
          {!reduced && (
            <motion.span
              aria-hidden
              className="pointer-events-none absolute inset-y-0 left-0 w-1/2 rounded-full"
              style={{ background: SHEEN, mixBlendMode: "screen" }}
              animate={{ x: ["-110%", "210%"] }}
              transition={{ duration: 1.6, ease: "linear", repeat: Infinity }}
            />
          )}
        </motion.div>
      </div>
    </div>
  );
}
