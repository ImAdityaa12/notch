// A ticked slider whose handle grows a round bubble that pulls out of the
// track like a drop of goo, swings with the speed of the drag, and a level
// word that rolls in under the bar. After the interaction of Aceternity's
// Preview Slider (https://ui.aceternity.com/interactions/preview-slider),
// written from scratch for the island.
//
// The goo is an SVG filter (blur, then a hard alpha threshold) over the
// fill, the handle, a small stem and the bubble, so where they meet they
// melt into one shape. The bubble's number sits in a separate, unfiltered
// layer that moves with it, so it stays sharp.
import {
  AnimatePresence,
  motion,
  useMotionValue,
  useReducedMotion,
  useSpring,
  useTransform,
  useVelocity,
} from "motion/react";
import {
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type WheelEvent,
} from "react";
import { cn } from "../lib/format";

/** Track centre, from the top of the slider. */
const TRACK_Y = 13;
const TRACK_H = 6;
const HANDLE = 12;
const STEM = 9;
const BUBBLE = 26;
/** How far the bubble's centre rises above the track when out. */
const RISE = 27;
const TICKS = 11;
/** Room around the track for the goo layer, so the filter never clips. */
const PAD_X = 20;
const PAD_TOP = 44;
/** Bouncy, like a drop settling. */
const DROP = { type: "spring", stiffness: 420, damping: 17, mass: 0.7 } as const;

export function GooSlider({
  label,
  value: current,
  dim,
  level,
  onLive,
  onCommit,
}: {
  label: string;
  /** 0 to 1. */
  value: number;
  /** Shown greyed, for example while muted. */
  dim?: boolean;
  /** The word under the bar for a value. */
  level: (v: number) => string;
  /** While dragging, at most once a frame. */
  onLive: (v: number) => void;
  /** A settled value: drag released, click, keys or wheel. */
  onCommit: (v: number) => void;
}) {
  const filter = `goo-${useId().replace(/:/g, "")}`;
  const reduced = useReducedMotion();
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  const [drag, setDrag] = useState<number | null>(null);
  const [hover, setHover] = useState(false);
  const [focus, setFocus] = useState(false);
  const frame = useRef(0);
  const value = drag ?? current;
  const open = hover || focus || drag !== null;

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // The handle's position in px drives everything, so its speed can swing
  // the bubble: dragging right, the bubble trails to the left.
  const x = useMotionValue(value * width);
  useEffect(() => x.set(value * width), [value, width, x]);
  const speed = useVelocity(x);
  const swing = useSpring(
    useTransform(speed, [-1400, 0, 1400], reduced ? [0, 0, 0] : [32, 0, -32]),
    { stiffness: 260, damping: 16 },
  );

  // The word under the bar rolls up when the level rises, down when it falls.
  const word = level(value);
  const prev = useRef({ word, value });
  const dir = value >= prev.current.value ? 1 : -1;
  useEffect(() => {
    prev.current = { word, value };
  }, [word, value]);

  const send = (v: number) => {
    cancelAnimationFrame(frame.current);
    frame.current = requestAnimationFrame(() => onLive(v));
  };
  const at = (e: PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  };
  const nudge = (delta: number) => onCommit(Math.min(1, Math.max(0, value + delta)));
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "ArrowRight" || e.key === "ArrowUp") nudge(0.02);
    if (e.key === "ArrowLeft" || e.key === "ArrowDown") nudge(-0.02);
  };
  const onWheel = (e: WheelEvent) => nudge(e.deltaY < 0 ? 0.02 : -0.02);

  const fill = dim ? "bg-fg-muted" : "bg-fg";
  const bubbleY = open ? -RISE : 0;
  const stemY = open ? -(HANDLE / 2 + STEM / 2) + 2 : 0;

  return (
    <div
      ref={ref}
      role="slider"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(value * 100)}
      aria-valuetext={`${Math.round(value * 100)}, ${word}`}
      tabIndex={0}
      className="relative h-10 flex-1 touch-none outline-none select-none"
      onPointerEnter={() => setHover(true)}
      onPointerLeave={() => setHover(false)}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        const v = at(e);
        setDrag(v);
        send(v);
      }}
      onPointerMove={(e) => {
        if (drag === null) return;
        const v = at(e);
        setDrag(v);
        send(v);
      }}
      onPointerUp={() => {
        // Keep the dropped value until the system confirms it.
        if (drag !== null) onCommit(drag);
        setDrag(null);
      }}
      onPointerCancel={() => setDrag(null)}
      onFocus={(e) => setFocus(e.currentTarget.matches(":focus-visible"))}
      onBlur={() => setFocus(false)}
      onKeyDown={onKeyDown}
      onWheel={onWheel}
    >
      <svg aria-hidden className="absolute size-0">
        <defs>
          <filter id={filter}>
            <feGaussianBlur in="SourceGraphic" stdDeviation="3" result="blur" />
            <feColorMatrix
              in="blur"
              values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 20 -9"
              result="goo"
            />
            <feComposite in="SourceGraphic" in2="goo" operator="atop" />
          </filter>
        </defs>
      </svg>

      {/* the empty track */}
      <div
        className="absolute inset-x-0 rounded-full bg-raised-3"
        style={{ top: TRACK_Y - TRACK_H / 2, height: TRACK_H }}
      />

      {/* goo: fill, handle, stem and bubble melt into one shape */}
      <div
        aria-hidden
        className="pointer-events-none absolute"
        style={{
          left: -PAD_X,
          right: -PAD_X,
          top: -PAD_TOP,
          bottom: 0,
          filter: `url(#${filter})`,
        }}
      >
        <motion.div
          className={cn("absolute rounded-full", fill)}
          style={{ left: PAD_X, top: PAD_TOP + TRACK_Y - TRACK_H / 2, height: TRACK_H, width: x }}
        />
        <motion.div className="absolute" style={{ left: PAD_X, top: PAD_TOP + TRACK_Y, x }}>
          <motion.div
            className={cn("absolute rounded-full", fill)}
            style={{ width: HANDLE, height: HANDLE, left: -HANDLE / 2, top: -HANDLE / 2 }}
            animate={{ scale: drag !== null ? 1.2 : 1 }}
            transition={DROP}
          />
          <motion.div className="absolute" style={{ rotate: swing, originX: 0, originY: 0 }}>
            <motion.div
              className={cn("absolute rounded-full", fill)}
              style={{ width: STEM, height: STEM, left: -STEM / 2, top: -STEM / 2 }}
              animate={{ y: stemY, scale: open ? 1 : 0.4 }}
              transition={{ ...DROP, stiffness: 300 }}
            />
            <motion.div
              className={cn("absolute rounded-full", fill)}
              style={{ width: BUBBLE, height: BUBBLE, left: -BUBBLE / 2, top: -BUBBLE / 2 }}
              initial={false}
              animate={{ y: bubbleY, scale: open ? 1 : 0.3 }}
              transition={DROP}
            />
          </motion.div>
        </motion.div>
      </div>

      {/* ticks, over the track */}
      <div
        aria-hidden
        className="pointer-events-none absolute inset-x-[3px]"
        style={{ top: TRACK_Y - 1, height: 2 }}
      >
        {Array.from({ length: TICKS }, (_, i) => {
          const t = i / (TICKS - 1);
          return (
            <span
              key={i}
              className={cn(
                "absolute top-0 size-[2px] -translate-x-1/2 rounded-full transition-colors duration-150",
                t <= value ? "bg-island/45" : "bg-fg/25",
              )}
              style={{ left: `${t * 100}%` }}
            />
          );
        })}
      </div>

      {/* the bubble's number, sharp, moving with the goo */}
      <motion.div
        aria-hidden
        className="pointer-events-none absolute"
        style={{ left: 0, top: TRACK_Y, x }}
      >
        <motion.div className="absolute" style={{ rotate: swing, originX: 0, originY: 0 }}>
          <motion.span
            className="absolute grid place-items-center text-12 font-semibold text-island tabular"
            style={{ width: BUBBLE, height: BUBBLE, left: -BUBBLE / 2, top: -BUBBLE / 2 }}
            initial={false}
            animate={{ y: bubbleY, scale: open ? 1 : 0.3, opacity: open ? 1 : 0 }}
            transition={DROP}
          >
            {Math.round(value * 100)}
          </motion.span>
        </motion.div>
      </motion.div>

      {/* the level, rolling in under the bar */}
      <div
        aria-hidden
        className="pointer-events-none absolute left-0 h-4 overflow-hidden text-12 text-fg-muted"
        style={{ top: TRACK_Y + 8 }}
      >
        <AnimatePresence mode="popLayout" initial={false} custom={dir}>
          <motion.span
            key={word}
            custom={dir}
            className="block whitespace-nowrap"
            variants={{
              enter: (d: number) => ({ y: d * 14, opacity: 0 }),
              center: { y: 0, opacity: 1 },
              exit: (d: number) => ({ y: d * -14, opacity: 0 }),
            }}
            initial="enter"
            animate="center"
            exit="exit"
            transition={{ type: "spring", stiffness: 500, damping: 34 }}
          >
            {word}
          </motion.span>
        </AnimatePresence>
      </div>
    </div>
  );
}
