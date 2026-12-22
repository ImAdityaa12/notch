// The user's GIF as the idle pill's background, in the same layer as the
// glass, under a soft wash when there is text on it. Every other state (the
// open island, music, the timer) has its own content, so it fades out there.
//
// Frames are decoded once, cut to the idle pill's shape at its pixel size;
// the canvas keeps that size and CSS object-fit: cover stretches it over
// whatever shape the island has while it fades, so the morph costs nothing. The idle ticker draws the frames.
import { useEffect, useRef } from "react";
import { cn } from "../lib/format";
import { frameAt, useFrames, useIdleMedia } from "../lib/idleMedia";
import { IDLE_MEDIA_SIZE } from "./Idle";
import { useTicker } from "../lib/ticker";

/** How the GIF shows in the current island state. */
export type Backdrop = "idle" | "idle-text" | "hidden";
/** Behind text in the idle pill: darkest in the middle, under the words. */
const IDLE_WASH =
  "radial-gradient(ellipse 60% 90% at 50% 50%, rgb(0 0 0 / 0.55), rgb(0 0 0 / 0.15) 70%, transparent)";

export function GifBackdrop({ mode, still }: { mode: Backdrop; still: boolean }) {
  const blob = useIdleMedia();
  // Decoded for the pill it fills, at the screen's pixel density.
  const dpr = Math.min(2, window.devicePixelRatio || 1);
  const frames = useFrames(blob, {
    w: Math.round(IDLE_MEDIA_SIZE.w * dpr),
    h: Math.round(IDLE_MEDIA_SIZE.h * dpr),
  });
  const canvas = useRef<HTMLCanvasElement>(null);
  const shown = useRef(-1);
  const visible = !!frames && mode !== "hidden";

  const draw = (i: number) => {
    const c = canvas.current;
    if (!c || !frames || i === shown.current) return;
    const ctx = c.getContext("2d");
    const bmp = frames.bitmaps[i];
    if (!ctx || !bmp) return;
    try {
      ctx.clearRect(0, 0, c.width, c.height);
      ctx.drawImage(bmp, 0, 0);
      shown.current = i;
    } catch {
      // The frames were just replaced; the next tick draws the new ones.
    }
  };

  useEffect(() => {
    shown.current = -1;
    draw(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [frames]);

  const playing = visible && !still && !!frames && frames.bitmaps.length > 1;
  useTicker(
    playing,
    (t) => frames && draw(frameAt(frames, t)),
    () => {},
  );

  if (!blob) return null;
  return (
    <div
      aria-hidden
      className={cn(
        "absolute inset-0 transition-opacity duration-300 ease-out",
        visible ? "opacity-100" : "opacity-0",
      )}
    >
      <canvas
        ref={canvas}
        width={frames?.w ?? 1}
        height={frames?.h ?? 1}
        // Its own layer while playing, so a new frame does not repaint the
        // glass and wash around it.
        className={cn("absolute inset-0 h-full w-full object-cover", playing && "will-change-transform")}
      />
      <div
        className={cn(
          "absolute inset-0 transition-opacity duration-300",
          mode === "idle-text" ? "opacity-100" : "opacity-0",
        )}
        style={{ background: IDLE_WASH }}
      />
    </div>
  );
}
