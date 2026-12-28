// PLAN.md section 6: every animation setting in the app lives here.
import type { TargetAndTransition, Transition, Variants } from "motion/react";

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

/** A line of a list that comes or goes: the ones below it glide along. */
export const fold: Variants = {
  open: { height: "auto", opacity: 1, transition: { height: glide, opacity: { duration: 0.2, ease } } },
  closed: { height: 0, opacity: 0, transition: { height: glide, opacity: { duration: 0.12, ease } } },
};

/** A figure that changes: the old one leaves upward, the new one follows. */
export const roll: Variants = {
  enter: { opacity: 0, y: 8 },
  center: { opacity: 1, y: 0, transition: { duration: 0.24, ease } },
  exit: { opacity: 0, y: -8, transition: { duration: 0.14, ease } },
};

/** The bell of a reminder. */
export const ring: { animate: TargetAndTransition; transition: Transition } = {
  animate: { rotate: [0, -14, 12, -8, 5, 0] },
  transition: { duration: 0.7, delay: 0.25, ease: "easeInOut", repeat: 1, repeatDelay: 1.6 },
};

/* Ticking something off, after arihantcodes' Task Checkbox on 21st.dev
   (https://21st.dev/@arihantcodes_1f7b8c4d/components/task-checkbox). */

/** The box fills. */
export const fill: Transition = { type: "spring", stiffness: 500, damping: 30 };
/** And jumps a little, while the check is drawn. */
export const jump = { scale: [1, 0.86, 1.1, 1] };
export const drawn: Transition = { duration: 0.2, delay: 0.06, ease };
/** So long it stays where it was, to be seen, before it goes to "Done". */
export const HOLD_MS = 650;

/* The large window (src/desk). */

/** Its parts come in one after another when it opens. */
export const enter = (i: number, from: { x?: number; y?: number }) => ({
  initial: { opacity: 0, ...from },
  animate: { opacity: 1, x: 0, y: 0 },
  transition: { ...morph, delay: 0.04 + i * 0.05 } as Transition,
});

/** Another page: along with the order in the navigation, or to the side into a
 *  mail and back out of it. */
export type Way = { x: number; y: number };
export const page: Variants = {
  enter: ({ x, y }: Way) => ({ opacity: 0, x: 28 * x, y: 16 * y }),
  center: { opacity: 1, x: 0, y: 0, transition: { ...glide, opacity: { duration: 0.18, ease } } },
  exit: ({ x, y }: Way) => ({ opacity: 0, x: -28 * x, y: -16 * y, transition: { duration: 0.12, ease } }),
};

/** A mail in the list: it glides away when it is archived, and those below it
 *  close the gap. The first ones come in one after another. */
export const ROW = 48;
export const mailRow: Variants = {
  first: { opacity: 0, x: -12 },
  closed: { opacity: 0, height: 0 },
  open: (i: number) => ({ opacity: 1, x: 0, height: ROW, transition: { ...stagger(i), height: glide } }),
  gone: { opacity: 0, x: 40, height: 0, transition: { opacity: { duration: 0.14, ease }, x: { duration: 0.2, ease }, height: { ...glide, delay: 0.06 } } },
};

/** A star, a dot or a check that appears. */
export const pop = {
  initial: { scale: 0 },
  animate: { scale: 1 },
  exit: { scale: 0, transition: { duration: 0.12 } },
  transition: { type: "spring", stiffness: 520, damping: 22 } as Transition,
};

/** A panel or a pill that comes up from the bottom edge. */
export const sheet: Variants = {
  hidden: { opacity: 0, y: 24, scale: 0.96, transition: { duration: 0.14, ease } },
  shown: { opacity: 1, y: 0, scale: 1, transition: morph },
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
