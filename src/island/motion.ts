// PLAN.md section 6: every animation setting in the app lives here.
import type { Transition, Variants } from "motion/react";

/** The one easing curve (unslop tokens). */
export const ease = [0.22, 1, 0.36, 1] as const;

/** The island's shape change. The only motion with a little bounce. */
export const morph: Transition = { type: "spring", visualDuration: 0.42, bounce: 0.18 };

/** Same spring with no overshoot, for the tab indicator and list highlights. */
export const glide: Transition = { type: "spring", visualDuration: 0.36, bounce: 0 };

/** Content swapping inside the island when its state changes. */
export const swap: Variants = {
  in: {
    opacity: 1,
    scale: 1,
    filter: "blur(0px)",
    // blur(0px) still costs a filter layer; end with none.
    transitionEnd: { filter: "none" },
    transition: { duration: 0.2, delay: 0.06, ease },
  },
  out: {
    opacity: 0,
    scale: 0.96,
    filter: "blur(4px)",
    transition: { duration: 0.12, ease },
  },
};

/** Moving between tabs: content slides 12px in the direction of travel. */
export const slide: Variants = {
  enter: (dir: number) => ({ opacity: 0, x: 12 * dir }),
  center: { opacity: 1, x: 0, transition: { duration: 0.2, ease } },
  exit: (dir: number) => ({
    opacity: 0,
    x: -12 * dir,
    transition: { duration: 0.14, ease },
  }),
};

/** The split bubble grows out of the side of the pill. */
export const bubble: Variants = {
  hidden: { opacity: 0, scale: 0.6, x: -24 },
  shown: { opacity: 1, scale: 1, x: 0 },
};

/* App search, after emiralbayrak038's Command Palette on 21st.dev
   (https://21st.dev/@emiralbayrak038/components/command-palette). */

/** The highlight sliding between results. */
export const hop: Transition = { type: "spring", stiffness: 520, damping: 40 };

/** Search arriving inside the island: a short rise on a firm spring. */
export const rise: Variants = {
  hidden: { opacity: 0, y: 6, scale: 0.98 },
  shown: { opacity: 1, y: 0, scale: 1, transition: { type: "spring", stiffness: 420, damping: 32 } },
};

/** Results stepping in from the left the first time the list paints
 *  (vovalopuh13's palette), at most eight steps deep. */
export const stagger = (i: number): Transition => ({
  type: "spring",
  stiffness: 400,
  damping: 28,
  delay: Math.min(i, 8) * 0.02,
});

/** The preview swapping to another app. */
export const preview: Variants = {
  enter: { opacity: 0, y: 10, filter: "blur(4px)" },
  center: {
    opacity: 1,
    y: 0,
    filter: "blur(0px)",
    transitionEnd: { filter: "none" },
    transition: { duration: 0.2, ease },
  },
  exit: { opacity: 0, y: -6, filter: "blur(2px)", transition: { duration: 0.12, ease } },
};
