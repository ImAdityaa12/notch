// One shared, low-rate clock for the idle animation.
//
// CSS keyframes looked like the cheap option, but in a transparent WebView2
// window Chromium recomposites at the display's full frame rate while any CSS
// animation runs, even a stepped one: about 15% of a core for three tiny
// moving shapes. A single timer that updates a few transforms 15 times a
// second draws a frame only when something changed. The idle motion is slow
// and small, so 15 fps reads as smooth.
//
// All subscribers run in the same timer task, so one tick is one frame.

import { useEffect, useRef } from "react";

export const IDLE_FPS = 15;

type Sub = (seconds: number) => void;
const subs = new Set<Sub>();
let timer = 0;

function subscribe(fn: Sub) {
  subs.add(fn);
  if (!timer) {
    timer = window.setInterval(() => {
      const t = performance.now() / 1000;
      subs.forEach((f) => f(t));
    }, 1000 / IDLE_FPS);
  }
  return () => {
    subs.delete(fn);
    if (subs.size === 0) {
      clearInterval(timer);
      timer = 0;
    }
  };
}

/** 0 → 1 → 0 over `period` seconds, eased like ease-in-out. */
export function wave(t: number, period: number) {
  return 0.5 - 0.5 * Math.cos((2 * Math.PI * t) / period);
}

const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

/** Run `fn` on every tick while `active`, unless Windows asks for reduced
 *  motion. `reset` runs when it stops, to put elements back at rest. */
export function useTicker(active: boolean, fn: Sub, reset: () => void) {
  const fnRef = useRef(fn);
  const resetRef = useRef(reset);
  fnRef.current = fn;
  resetRef.current = reset;

  useEffect(() => {
    if (!active || reducedMotion.matches) {
      resetRef.current();
      return;
    }
    const off = subscribe((t) => fnRef.current(t));
    return () => {
      off();
      resetRef.current();
    };
  }, [active]);
}
