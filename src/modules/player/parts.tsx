// Visual parts of "Dither Music Player" by wolfie2007 on 21st.dev
// (https://21st.dev/@wolfie2007/components/dither-music-player), kept as
// published except: its audio engine is left out (Notch drives the parts from
// the Windows media session instead), the equalizer is shorter, and the
// title is sized for the island.
/* eslint-disable */
import * as React from "react";
import { AnimatePresence, motion } from "motion/react";

// --- utils.ts ---
export function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (clean.length === 3) {
    const r = parseInt(clean[0] + clean[0], 16);
    const g = parseInt(clean[1] + clean[1], 16);
    const b = parseInt(clean[2] + clean[2], 16);
    if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return [r, g, b];
  }
  if (clean.length === 6) {
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    if (Number.isFinite(r) && Number.isFinite(g) && Number.isFinite(b)) return [r, g, b];
  }
  return [255, 255, 255];
}

export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const whole = Math.floor(seconds);
  const mins = Math.floor(whole / 60);
  const secs = whole % 60;
  return `${mins}:${secs < 10 ? "0" : ""}${secs}`;
}

// --- useRafLoop.ts ---
/**
 * Callback signature for shared-loop subscribers.
 * Return `true` to keep the loop running on the next frame, or `false` when settled.
 */
export type RafSubscriber = (dt: number, nowMs: number) => boolean;

export interface AdaptiveQualityState {
  /** Current dither cell size in CSS px (4 default, steps to 6 under load). */
  cellSize: number;
  /** Whether pointer depth parallax/tilt is disabled by the governor. */
  disablePointerDepth: boolean;
  /** Whether the background dither animation is frozen by the governor. */
  freezeBackground: boolean;
}

export interface SharedRafController {
  /** Register a frame callback. Returns an unsubscribe function. */
  subscribe: (id: string, fn: RafSubscriber) => () => void;
  /** Request the loop to wake up (e.g., on pointer move, hover, or playback start). */
  wake: () => void;
  /** Current adaptive quality state. */
  getQuality: () => AdaptiveQualityState;
  /** Subscribe to quality downgrades. */
  onQualityChange: (listener: (q: AdaptiveQualityState) => void) => () => void;
}

/**
 * One shared `requestAnimationFrame` loop for all canvases & physics inside MusicPlayer.
 * - Stops completely when all subscribers return `false` (zero idle CPU).
 * - Pauses when `document.hidden` or when the player is off-screen.
 * - Includes an adaptive frame-time governor (steps down after 2s over budget).
 */
/** Frame rate of the player's shared animation loop. */
const PLAYER_FPS = 30;

export function useRafLoop(containerRef: React.RefObject<HTMLElement | null>): SharedRafController {
  const subscribersRef = React.useRef<Map<string, RafSubscriber>>(new Map());
  const qualityListenersRef = React.useRef<Set<(q: AdaptiveQualityState) => void>>(new Set());
  const rafIdRef = React.useRef<number | null>(null);
  const lastTimeRef = React.useRef<number>(0);
  const visibleRef = React.useRef<boolean>(true);
  const onScreenRef = React.useRef<boolean>(true);
  const overBudgetMsRef = React.useRef<number>(0);

  const qualityRef = React.useRef<AdaptiveQualityState>({
    cellSize: 2.5,
    disablePointerDepth: false,
    freezeBackground: false,
  });

  const emitQuality = React.useCallback((next: AdaptiveQualityState) => {
    qualityRef.current = next;
    for (const listener of qualityListenersRef.current) {
      listener(next);
    }
  }, []);

  const stop = React.useCallback(() => {
    if (rafIdRef.current !== null && typeof cancelAnimationFrame !== "undefined") {
      cancelAnimationFrame(rafIdRef.current);
      rafIdRef.current = null;
    }
    lastTimeRef.current = 0;
  }, []);

  const tick = React.useCallback(
    (nowMs: number) => {
      rafIdRef.current = null;
      if (!visibleRef.current || !onScreenRef.current) {
        lastTimeRef.current = 0;
        return;
      }
      // Run the player at most at PLAYER_FPS: on a 120 Hz panel every frame
      // of the transparent window costs the GPU process, and the dots and
      // canvases here read as smooth at 30.
      if (lastTimeRef.current && nowMs - lastTimeRef.current < 1000 / PLAYER_FPS - 2) {
        rafIdRef.current = requestAnimationFrame(tick);
        return;
      }

      const prev = lastTimeRef.current || nowMs;
      const rawDt = Math.max(0, (nowMs - prev) / 1000);
      lastTimeRef.current = nowMs;
      // Clamp dt for stability across tab switches; two frames at most.
      const dt = Math.min(rawDt, 2 / PLAYER_FPS);

      const frameStart = typeof performance !== "undefined" ? performance.now() : nowMs;
      let keepAlive = false;
      for (const fn of subscribersRef.current.values()) {
        if (fn(dt, nowMs)) {
          keepAlive = true;
        }
      }
      const frameCost = (typeof performance !== "undefined" ? performance.now() : nowMs) - frameStart;

      // Adaptive governor: if frame work or cadence stays over budget for 2s, step down cleanly.
      if (rawDt > 0 && (rawDt > 1.5 / PLAYER_FPS || frameCost > 10)) {
        overBudgetMsRef.current += rawDt * 1000;
        if (overBudgetMsRef.current >= 2000) {
          overBudgetMsRef.current = 0;
          const q = qualityRef.current;
          if (q.cellSize < 6) {
            emitQuality({ ...q, cellSize: 6 });
          } else if (!q.disablePointerDepth) {
            emitQuality({ ...q, disablePointerDepth: true });
          } else if (!q.freezeBackground) {
            emitQuality({ ...q, freezeBackground: true });
          }
        }
      } else {
        overBudgetMsRef.current = Math.max(0, overBudgetMsRef.current - rawDt * 500);
      }

      if (keepAlive && typeof requestAnimationFrame !== "undefined") {
        rafIdRef.current = requestAnimationFrame(tick);
      } else {
        lastTimeRef.current = 0;
      }
    },
    [emitQuality]
  );

  const wake = React.useCallback(() => {
    if (typeof window === "undefined" || typeof requestAnimationFrame === "undefined") return;
    if (!visibleRef.current || !onScreenRef.current) return;
    if (rafIdRef.current !== null) return;
    lastTimeRef.current = performance.now();
    rafIdRef.current = requestAnimationFrame(tick);
  }, [tick]);

  React.useEffect(() => {
    if (typeof document === "undefined") return;
    const onVisibility = () => {
      visibleRef.current = !document.hidden;
      if (!visibleRef.current) {
        stop();
      } else {
        wake();
      }
    };
    visibleRef.current = !document.hidden;
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, [stop, wake]);

  React.useEffect(() => {
    const node = containerRef.current;
    if (!node || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[0];
        if (!entry) return;
        onScreenRef.current = entry.isIntersecting;
        if (!entry.isIntersecting) {
          stop();
        } else {
          wake();
        }
      },
      { threshold: 0.01 }
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [containerRef, stop, wake]);

  React.useEffect(() => () => stop(), [stop]);

  return React.useMemo(
    () => ({
      subscribe: (id: string, fn: RafSubscriber) => {
        subscribersRef.current.set(id, fn);
        wake();
        return () => {
          subscribersRef.current.delete(id);
        };
      },
      wake,
      getQuality: () => qualityRef.current,
      onQualityChange: (listener: (q: AdaptiveQualityState) => void) => {
        qualityListenersRef.current.add(listener);
        return () => {
          qualityListenersRef.current.delete(listener);
        };
      },
    }),
    [wake]
  );
}

// --- Squircle.tsx ---
/**
 * Generates an SVG superellipse (Figma-style squircle, cornerSmoothing ~ 0.6) path
 * for a given width, height, and corner radius.
 */
export function getSquirclePath(
  width: number,
  height: number,
  radius: number,
  smoothing = 0.6
): string {
  const w = Math.max(0, width);
  const h = Math.max(0, height);
  if (w === 0 || h === 0) return "";

  const maxR = Math.min(w, h) / 2;
  const r = Math.max(0, Math.min(radius, maxR));
  if (r <= 0.5) {
    return `M0,0 H${w} V${h} H0 Z`;
  }

  // Extend the tangent run-out based on cornerSmoothing (Figma 0.6 ≈ 1.28x radius, clamped).
  const p = Math.min(maxR, r * (1 + smoothing * 0.48));
  // Pull control handles inward for continuous curvature (G2-like smooth transition).
  const k = r * (0.45 * (1 - smoothing * 0.35));

  return [
    `M ${p.toFixed(2)},0`,
    `L ${(w - p).toFixed(2)},0`,
    `C ${(w - k).toFixed(2)},0 ${w.toFixed(2)},${k.toFixed(2)} ${w.toFixed(2)},${p.toFixed(2)}`,
    `L ${w.toFixed(2)},${(h - p).toFixed(2)}`,
    `C ${w.toFixed(2)},${(h - k).toFixed(2)} ${(w - k).toFixed(2)},${h.toFixed(2)} ${(w - p).toFixed(2)},${h.toFixed(2)}`,
    `L ${p.toFixed(2)},${h.toFixed(2)}`,
    `C ${k.toFixed(2)},${h.toFixed(2)} 0,${(h - k).toFixed(2)} 0,${(h - p).toFixed(2)}`,
    `L 0,${p.toFixed(2)}`,
    `C 0,${k.toFixed(2)} ${k.toFixed(2)},0 ${p.toFixed(2)},0`,
    "Z",
  ].join(" ");
}

export interface SquircleProps {
  radius: number;
  smoothing?: number;
  /** Optional 1px inner stroke color drawn inside the squircle path. */
  strokeColor?: string;
  /** Optional top-edge highlight color fading down to transparent. */
  topHighlightColor?: string;
  className?: string;
  style?: React.CSSProperties;
  children?: React.ReactNode;
}

/**
 * Clips children to a true superellipse squircle path and optionally draws
 * a crisp 1px inner stroke + top-edge highlight inside the path.
 */
export function Squircle({
  radius,
  smoothing = 0.6,
  strokeColor,
  topHighlightColor,
  className,
  style,
  children,
}: SquircleProps) {
  const ref = React.useRef<HTMLDivElement | null>(null);
  const [size, setSize] = React.useState({ w: 0, h: 0 });
  const gradId = React.useId().replace(/:/g, "");

  React.useLayoutEffect(() => {
    const node = ref.current;
    if (!node) return;
    const measure = () => {
      const w = node.clientWidth;
      const h = node.clientHeight;
      setSize((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(node);
    return () => ro.disconnect();
  }, []);

  const path = React.useMemo(
    () => getSquirclePath(size.w, size.h, radius, smoothing),
    [size.w, size.h, radius, smoothing]
  );

  return (
    <div
      ref={ref}
      className={`relative ${className ?? ""}`}
      style={{
        ...style,
        clipPath: path ? `path('${path}')` : undefined,
        WebkitClipPath: path ? `path('${path}')` : undefined,
      }}
    >
      {children}

      {(strokeColor || topHighlightColor) && size.w > 0 && size.h > 0 ? (
        <svg
          aria-hidden="true"
          viewBox={`0 0 ${size.w} ${size.h}`}
          className="pointer-events-none absolute inset-0 z-30 h-full w-full"
          fill="none"
        >
          {topHighlightColor ? (
            <defs>
              <linearGradient id={`${gradId}-hi`} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={topHighlightColor} />
                <stop offset="28%" stopColor="rgba(255,255,255,0)" />
              </linearGradient>
            </defs>
          ) : null}
          {strokeColor ? (
            <path d={path} stroke={strokeColor} strokeWidth={2} vectorEffect="non-scaling-stroke" />
          ) : null}
          {topHighlightColor ? (
            <path
              d={path}
              stroke={`url(#${gradId}-hi)`}
              strokeWidth={2}
              vectorEffect="non-scaling-stroke"
            />
          ) : null}
        </svg>
      ) : null}
    </div>
  );
}

/** Squircle-shaped focus ring overlay (2px stroke, 3px outside the button). */
export function SquircleFocusRing({
  size,
  radius,
  visible,
}: {
  size: number;
  radius: number;
  visible: boolean;
}) {
  const pad = 3;
  const outer = size + pad * 2;
  const path = React.useMemo(
    () => getSquirclePath(size + pad, size + pad, radius + pad * 0.5, 0.6),
    [size, pad, radius]
  );

  return (
    <svg
      aria-hidden="true"
      viewBox={`0 0 ${outer} ${outer}`}
      className="pointer-events-none absolute -inset-[3px] z-30 transition-opacity duration-150"
      style={{ width: outer, height: outer, opacity: visible ? 1 : 0 }}
      fill="none"
    >
      <g transform={`translate(${pad * 0.5}, ${pad * 0.5})`}>
        <path d={path} stroke="rgba(255, 255, 255, 0.8)" strokeWidth={2} />
      </g>
    </svg>
  );
}

// --- useAudioEngine.ts ---
export interface MusicTrack {
  src: string;
  title: string;
  artist: string;
  artwork: string;
}

export type PlayerStatus =
  | "loading"
  | "ready"
  | "playing"
  | "paused"
  | "buffering"
  | "error"
  | "ended";

export interface AudioEngineState {
  status: PlayerStatus;
  trackIndex: number;
  duration: number;
  isBuffering: boolean;
  volume: number;
  muted: boolean;
}

export interface AudioEngineControls {
  state: AudioEngineState;
  togglePlay: () => void;
  play: () => void;
  pause: () => void;
  next: () => void;
  prev: () => void;
  seek: (seconds: number) => void;
  retry: () => void;
  setVolume: (volume: number) => void;
  setMuted: (muted: boolean) => void;
  /** Read current playback time directly inside RAF loops (avoids 4Hz timeupdate choppiness). */
  getCurrentTime: () => number;
  /** Read buffered fraction (0..1) directly inside RAF loops. */
  getBufferedRatio: () => number;
  /** Sample & smooth the 9 log-spaced spectrum bands (40Hz..12kHz) + bass in the RAF loop. */
  sampleSpectrum: (dt: number) => { bands: Float32Array; bass: number };
  /** Read current smoothed bass (0..1). */
  getBass: () => number;
}


export const BAND_COUNT = 24;

export function syntheticSpectrum(t: number, out: Float32Array): void {
  for (let i = 0; i < BAND_COUNT; i += 1) {
    const freq = 2.1 + i * 0.73;
    const phase = i * 1.37;
    const wave =
      0.5 +
      0.28 * Math.sin(t * freq + phase) +
      0.16 * Math.sin(t * (freq * 1.61) - phase * 0.5) +
      0.08 * Math.cos(t * 7.4 + i * 2.1);
    const tilt = 1 - i * 0.05;
    out[i] = Math.max(0.04, Math.min(1, wave * tilt));
  }
}

// --- DitherBackground.tsx ---
//
// The album art as an ordered 8x8 Bayer dot screen behind the player.
//
// This was a WebGL fragment shader. A WebGL context in WebView2 makes the GPU
// process set up about 220 MB that it keeps after the context is lost, for
// as long as the app runs, and the panel made a new context each time it
// opened. A dot per cell is little work, so it is now drawn on the CPU into a
// 2D canvas: the per-cell values that depend only on the art and the size are
// computed once, and a frame only works out each dot's radius and writes its
// pixels. Same math as the shader, same look.

function parseHexColor(hex: string): [number, number, number] {
  const [r, g, b] = parseHexRgb(hex);
  return [r / 255, g / 255, b / 255];
}

/** Exact cubic-bezier(0.65, 0, 0.35, 1) evaluation for the 800ms dissolve. */
function easeInOutCubicBezier(t: number): number {
  const u = Math.max(0, Math.min(1, t));
  let s = u;
  for (let i = 0; i < 4; i += 1) {
    const inv = 1 - s;
    const x = 3 * inv * inv * s * 0.65 + 3 * inv * s * s * 0.35 + s * s * s;
    const dx = 3 * inv * inv * 0.65 + 6 * inv * s * (0.35 - 0.65) + 3 * s * s * (1 - 0.35);
    if (Math.abs(dx) < 1e-5) break;
    s = Math.max(0, Math.min(1, s - (x - u) / dx));
  }
  return s * s * s;
}

export interface DitherBackgroundProps {
  artworkSrc: string;
  color: string;
  grain: number;
  isPlaying: boolean;
  isHovered: boolean;
  reducedMotion: boolean;
  shockwaveKey: number;
  getBass: () => number;
  thumbCenter?: { x: number; y: number };
  playCenter?: { x: number; y: number };
  raf: SharedRafController;
}

/** The artwork, downscaled to at most 128 px, as RGB in 0..1. */
interface ArtPixels {
  w: number;
  h: number;
  rgb: Float32Array;
  aspect: number;
}

/** Everything about the cells that only changes with the art or the size. */
interface CellGrid {
  pxW: number;
  pxH: number;
  cell: number;
  cols: number;
  rows: number;
  /** First pixel column/row of each cell column/row, plus one past the end. */
  colStart: Int32Array;
  rowStart: Int32Array;
  vMask: Float32Array;
  bayer: Float32Array;
  /** Dissolve threshold: radial distance from the thumbnail plus Bayer. */
  threshold: Float32Array;
  noiseL: Float32Array;
  /** Per cell, sampled from the old and the new art (3 floats each). */
  rgbOld: Float32Array;
  rgbNew: Float32Array;
  lumOld: Float32Array;
  lumNew: Float32Array;
  /** Which art the samples came from, to know when to sample again. */
  artOld: ArtPixels | null;
  artNew: ArtPixels | null;
  thumbX: number;
  thumbY: number;
  image: ImageData;
}

function smoothstep(e0: number, e1: number, x: number): number {
  const t = Math.max(0, Math.min(1, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
}

function bayer2(x: number, y: number): number {
  return ((x & 1) * 2 + (y & 1) * 3) % 4;
}

/** The shader's 8x8 Bayer value for a cell, in 0..1. */
function bayer8(x: number, y: number): number {
  return (bayer2(x >> 2, y >> 2) * 16 + bayer2(x >> 1, y >> 1) * 4 + bayer2(x, y) + 0.5) / 64;
}

function fract(v: number): number {
  return v - Math.floor(v);
}

/** The shader's hash12, a stable pseudo-random value per cell. */
function hash12(x: number, y: number): number {
  let a = fract(x * 0.1031);
  let b = fract(y * 0.1031);
  let c = fract(x * 0.1031);
  const d = a * (b + 33.33) + b * (c + 33.33) + c * (a + 33.33);
  a += d;
  b += d;
  c += d;
  return fract((a + b) * c);
}

function luminance(r: number, g: number, b: number): number {
  let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  l = Math.pow(Math.max(l, 0), 0.9);
  return Math.max(0, Math.min(1, (l - 0.5) * 1.25 + 0.5));
}

/** Bilinear, clamped sample of the art at uv, as the GPU's LINEAR filter. */
function sampleArt(art: ArtPixels, u: number, v: number, out: Float32Array, at: number) {
  const fx = Math.max(0, Math.min(art.w - 1, u * art.w - 0.5));
  const fy = Math.max(0, Math.min(art.h - 1, v * art.h - 0.5));
  const x0 = Math.floor(fx);
  const y0 = Math.floor(fy);
  const x1 = Math.min(art.w - 1, x0 + 1);
  const y1 = Math.min(art.h - 1, y0 + 1);
  const tx = fx - x0;
  const ty = fy - y0;
  const p = art.rgb;
  for (let k = 0; k < 3; k += 1) {
    const a = p[(y0 * art.w + x0) * 3 + k];
    const b = p[(y0 * art.w + x1) * 3 + k];
    const c = p[(y1 * art.w + x0) * 3 + k];
    const d = p[(y1 * art.w + x1) * 3 + k];
    out[at + k] = (a + (b - a) * tx) * (1 - ty) + (c + (d - c) * tx) * ty;
  }
}

/** Cover-fit, anchored so the figure sits behind the header. */
function coverU(u: number, cardAspect: number, texAspect: number): number {
  if (cardAspect > texAspect) return Math.max(0, Math.min(1, u));
  const ratio = cardAspect / Math.max(texAspect, 0.01);
  return Math.max(0, Math.min(1, (u - 0.5) * ratio + 0.5));
}

function coverV(v: number, cardAspect: number, texAspect: number): number {
  if (cardAspect > texAspect) return Math.max(0, Math.min(1, v * (texAspect / cardAspect)));
  return Math.max(0, Math.min(1, v));
}

function sampleAll(grid: CellGrid, art: ArtPixels | null, rgb: Float32Array, lum: Float32Array) {
  if (!art) return;
  const aspect = grid.pxW / Math.max(grid.pxH, 1);
  for (let cy = 0, i = 0; cy < grid.rows; cy += 1) {
    const v = Math.max(0, Math.min(1, ((cy + 0.5) * grid.cell) / grid.pxH));
    for (let cx = 0; cx < grid.cols; cx += 1, i += 1) {
      if (grid.vMask[i] <= 0.001) continue;
      const u = Math.max(0, Math.min(1, ((cx + 0.5) * grid.cell) / grid.pxW));
      sampleArt(art, coverU(u, aspect, art.aspect), coverV(v, aspect, art.aspect), rgb, i * 3);
      lum[i] = luminance(rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]);
    }
  }
}

function buildGrid(pxW: number, pxH: number, cell: number, thumbX: number, thumbY: number): CellGrid {
  const cols = Math.ceil(pxW / cell);
  const rows = Math.ceil(pxH / cell);
  const n = cols * rows;
  // Pixel x belongs to cell floor((x + 0.5) / cell), as with gl_FragCoord.
  const starts = (count: number, size: number) => {
    const out = new Int32Array(count + 1);
    for (let i = 0; i <= count; i += 1) out[i] = Math.min(size, Math.max(0, Math.ceil(i * cell - 0.5)));
    return out;
  };
  const grid: CellGrid = {
    pxW,
    pxH,
    cell,
    cols,
    rows,
    colStart: starts(cols, pxW),
    rowStart: starts(rows, pxH),
    vMask: new Float32Array(n),
    bayer: new Float32Array(n),
    threshold: new Float32Array(n),
    noiseL: new Float32Array(n),
    rgbOld: new Float32Array(n * 3),
    rgbNew: new Float32Array(n * 3),
    lumOld: new Float32Array(n),
    lumNew: new Float32Array(n),
    artOld: null,
    artNew: null,
    thumbX,
    thumbY,
    image: new ImageData(pxW, pxH),
  };
  const diag = Math.max(Math.hypot(pxW, pxH), 1);
  for (let cy = 0, i = 0; cy < rows; cy += 1) {
    const centerY = (cy + 0.5) * cell;
    const v = Math.max(0, Math.min(1, centerY / pxH));
    // Vertical alpha mask: 1.0 at 0%, 0.85 at 30%, 0.25 at 55%, 0.0 at 70%.
    const mask =
      v > 0.55
        ? 0.25 + (0 - 0.25) * smoothstep(0.55, 0.7, v)
        : v > 0.3
          ? 0.85 + (0.25 - 0.85) * smoothstep(0.3, 0.55, v)
          : 1 + (0.85 - 1) * smoothstep(0, 0.3, v);
    for (let cx = 0; cx < cols; cx += 1, i += 1) {
      const centerX = (cx + 0.5) * cell;
      grid.vMask[i] = mask;
      const b = bayer8(cx, cy);
      grid.bayer[i] = b;
      const radial = Math.hypot(centerX - thumbX, centerY - thumbY) / diag;
      grid.threshold[i] = 0.7 * Math.max(0, Math.min(1, radial * 1.15)) + 0.3 * b;
      grid.noiseL[i] = 0.22 + 0.28 * hash12(cx, cy);
    }
  }
  return grid;
}

interface Frame {
  color: [number, number, number];
  hasOld: boolean;
  hasNew: boolean;
  bias: number;
  dissolve: number;
  shockActive: boolean;
  shockProgress: number;
  shockX: number;
  shockY: number;
  shockWidth: number;
  shockMaxRadius: number;
}

/** One frame of dots into the grid's ImageData. */
function rasterize(grid: CellGrid, f: Frame) {
  const { cell, cols, rows, colStart, rowStart, pxW } = grid;
  const data = grid.image.data;
  data.fill(0);
  const none = !f.hasNew && !f.hasOld;
  const maxAlpha = none ? 0.08 : 0.42;
  const aa = 0.65;
  const shockSigma2 = 2 * f.shockWidth * f.shockWidth * 0.25;
  const ringPos = f.shockProgress * f.shockMaxRadius;
  const [cr, cg, cb] = f.color;
  for (let cy = 0, i = 0; cy < rows; cy += 1) {
    const centerY = (cy + 0.5) * cell;
    const y0 = rowStart[cy];
    const y1 = rowStart[cy + 1];
    for (let cx = 0; cx < cols; cx += 1, i += 1) {
      const mask = grid.vMask[i];
      if (mask <= 0.001) continue;
      const th = grid.threshold[i];
      const m = smoothstep(th - 0.08, th + 0.08, f.dissolve);
      const lumOld = f.hasOld ? grid.lumOld[i] : grid.noiseL[i];
      const lumNew = f.hasNew ? grid.lumNew[i] : grid.noiseL[i];
      const L = lumOld + (lumNew - lumOld) * m;

      let r = cr;
      let g = cg;
      let b = cb;
      if (!none) {
        const o = i * 3;
        const ro = f.hasOld ? grid.rgbOld[o] : cr;
        const go = f.hasOld ? grid.rgbOld[o + 1] : cg;
        const bo = f.hasOld ? grid.rgbOld[o + 2] : cb;
        const rn = f.hasNew ? grid.rgbNew[o] : cr;
        const gn = f.hasNew ? grid.rgbNew[o + 1] : cg;
        const bn = f.hasNew ? grid.rgbNew[o + 2] : cb;
        const ar = ro + (rn - ro) * m;
        const ag = go + (gn - go) * m;
        const ab = bo + (bn - bo) * m;
        // Boost color richness slightly so colorful art reads in fine dots.
        const gray = 0.299 * ar + 0.587 * ag + 0.114 * ab;
        r = Math.max(0, Math.min(1, gray + (ar - gray) * 1.28));
        g = Math.max(0, Math.min(1, gray + (ag - gray) * 1.28));
        b = Math.max(0, Math.min(1, gray + (ab - gray) * 1.28));
      }

      const centerX = (cx + 0.5) * cell;
      let shock = 0;
      if (f.shockActive) {
        const ringDist = Math.abs(Math.hypot(centerX - f.shockX, centerY - f.shockY) - ringPos);
        shock = 0.5 * Math.exp(-(ringDist * ringDist) / shockSigma2) * (1 - f.shockProgress);
      }
      const radius = 0.46 * cell * smoothstep(-0.08, 0.08, L + f.bias + shock - grid.bayer[i]);
      if (radius + aa <= 0) continue;
      const peak = mask * maxAlpha * 255;
      const R = r * 255;
      const G = g * 255;
      const B = b * 255;
      const x0 = colStart[cx];
      const x1 = colStart[cx + 1];
      for (let y = y0; y < y1; y += 1) {
        const dy = y + 0.5 - centerY;
        let at = (y * pxW + x0) * 4;
        for (let x = x0; x < x1; x += 1, at += 4) {
          const dx = x + 0.5 - centerX;
          const d = Math.sqrt(dx * dx + dy * dy);
          const a = (1 - smoothstep(radius - aa, radius + aa, d)) * peak;
          if (a < 0.5) continue;
          data[at] = R;
          data[at + 1] = G;
          data[at + 2] = B;
          data[at + 3] = a;
        }
      }
    }
  }
}

/** Decode the artwork at most 128 px on its longest side, as the shader's
 *  texture was. */
async function loadArtPixels(src: string): Promise<ArtPixels | null> {
  const img = new window.Image();
  img.src = src;
  await img.decode();
  const w = img.naturalWidth || 128;
  const h = img.naturalHeight || 128;
  const scale = Math.min(1, 128 / Math.max(w, h));
  const tw = Math.max(1, Math.round(w * scale));
  const th = Math.max(1, Math.round(h * scale));
  const c = document.createElement("canvas");
  c.width = tw;
  c.height = th;
  const ctx = c.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  ctx.imageSmoothingQuality = "medium";
  ctx.drawImage(img, 0, 0, tw, th);
  const px = ctx.getImageData(0, 0, tw, th).data;
  const rgb = new Float32Array(tw * th * 3);
  for (let i = 0, j = 0; i < px.length; i += 4, j += 3) {
    rgb[j] = px[i] / 255;
    rgb[j + 1] = px[i + 1] / 255;
    rgb[j + 2] = px[i + 2] / 255;
  }
  return { w: tw, h: th, rgb, aspect: w / Math.max(1, h) };
}

export const DitherBackground = React.memo(function DitherBackground({
  artworkSrc,
  color,
  grain,
  isPlaying,
  isHovered,
  reducedMotion,
  shockwaveKey,
  getBass,
  thumbCenter = { x: 74, y: 74 },
  playCenter = { x: 200, y: 266 },
  raf,
}: DitherBackgroundProps) {
  const canvasRef = React.useRef<HTMLCanvasElement | null>(null);
  const gridRef = React.useRef<CellGrid | null>(null);
  const artOldRef = React.useRef<ArtPixels | null>(null);
  const artNewRef = React.useRef<ArtPixels | null>(null);

  const sizeRef = React.useRef({ cssW: 0, cssH: 0 });
  const dissolveRef = React.useRef(1);
  const dissolveActiveRef = React.useRef(false);

  const hoverBiasRef = React.useRef(0);
  const bassBiasRef = React.useRef(0);
  const lastBassStepAtRef = React.useRef(0);
  const targetBassBiasRef = React.useRef(0);

  const shockProgressRef = React.useRef(0);
  const shockActiveRef = React.useRef(false);
  const lastShockKeyRef = React.useRef(shockwaveKey);

  const propsRef = React.useRef({
    color,
    grain,
    isPlaying,
    isHovered,
    reducedMotion,
    thumbCenter,
    playCenter,
    getBass,
  });
  propsRef.current = {
    color,
    grain,
    isPlaying,
    isHovered,
    reducedMotion,
    thumbCenter,
    playCenter,
    getBass,
  };

  const drawFrame = React.useCallback(
    (dt: number, nowMs: number): boolean => {
      const canvas = canvasRef.current;
      if (!canvas) return false;

      const cssW = sizeRef.current.cssW || canvas.clientWidth;
      const cssH = sizeRef.current.cssH || canvas.clientHeight;
      if (cssW <= 0 || cssH <= 0) return false;

      const p = propsRef.current;
      const quality = raf.getQuality();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const pxW = Math.max(1, Math.round(cssW * dpr));
      const pxH = Math.max(1, Math.round(cssH * dpr));

      let stillAnimating = false;

      const targetHover = p.isHovered ? 0.03 : 0;
      if (Math.abs(hoverBiasRef.current - targetHover) > 0.0004) {
        hoverBiasRef.current += (targetHover - hoverBiasRef.current) * Math.min(1, dt / 0.12);
        stillAnimating = true;
      } else {
        hoverBiasRef.current = targetHover;
      }

      if (p.isPlaying && !p.reducedMotion && !quality.freezeBackground) {
        if (nowMs - lastBassStepAtRef.current >= 160) {
          lastBassStepAtRef.current = nowMs;
          targetBassBiasRef.current = p.getBass() * 0.07;
        }
        const tau = targetBassBiasRef.current > bassBiasRef.current ? 0.06 : 0.3;
        bassBiasRef.current += (targetBassBiasRef.current - bassBiasRef.current) * Math.min(1, dt / tau);
        stillAnimating = true;
      } else if (Math.abs(bassBiasRef.current) > 0.0004) {
        bassBiasRef.current += (0 - bassBiasRef.current) * Math.min(1, dt / 0.18);
        stillAnimating = true;
      } else {
        bassBiasRef.current = 0;
      }

      if (dissolveActiveRef.current) {
        const dur = p.reducedMotion ? 0.18 : 0.8;
        dissolveRef.current = Math.min(1, dissolveRef.current + dt / dur);
        if (dissolveRef.current >= 1) {
          dissolveActiveRef.current = false;
        } else {
          stillAnimating = true;
        }
      }

      if (shockActiveRef.current) {
        shockProgressRef.current = Math.min(1, shockProgressRef.current + dt / 0.6);
        if (shockProgressRef.current >= 1) {
          shockActiveRef.current = false;
          shockProgressRef.current = 0;
        } else {
          stillAnimating = true;
        }
      }

      const cell = Math.max(p.grain, quality.cellSize) * dpr;
      const thumbX = p.thumbCenter.x * dpr;
      const thumbY = p.thumbCenter.y * dpr;
      let grid = gridRef.current;
      if (
        !grid ||
        grid.pxW !== pxW ||
        grid.pxH !== pxH ||
        grid.cell !== cell ||
        grid.thumbX !== thumbX ||
        grid.thumbY !== thumbY
      ) {
        grid = buildGrid(pxW, pxH, cell, thumbX, thumbY);
        gridRef.current = grid;
      }
      if (grid.artOld !== artOldRef.current) {
        grid.artOld = artOldRef.current;
        sampleAll(grid, grid.artOld, grid.rgbOld, grid.lumOld);
      }
      if (grid.artNew !== artNewRef.current) {
        grid.artNew = artNewRef.current;
        sampleAll(grid, grid.artNew, grid.rgbNew, grid.lumNew);
      }

      rasterize(grid, {
        color: parseHexColor(p.color),
        hasOld: !!grid.artOld,
        hasNew: !!grid.artNew,
        bias: hoverBiasRef.current + bassBiasRef.current,
        dissolve: easeInOutCubicBezier(dissolveRef.current),
        shockActive: shockActiveRef.current,
        shockProgress: shockProgressRef.current,
        shockX: p.playCenter.x * dpr,
        shockY: p.playCenter.y * dpr,
        shockWidth: 60 * dpr,
        shockMaxRadius: Math.hypot(cssW, cssH) * dpr,
      });

      if (canvas.width !== pxW || canvas.height !== pxH) {
        canvas.width = pxW;
        canvas.height = pxH;
      }
      canvas.getContext("2d")?.putImageData(grid.image, 0, 0);
      return stillAnimating;
    },
    [raf]
  );

  // Size the canvas via ResizeObserver and draw a static frame on mount & resize.
  React.useLayoutEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const updateSize = () => {
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      if (w > 0 && h > 0) {
        sizeRef.current = { cssW: w, cssH: h };
        drawFrame(0, performance.now());
      }
    };

    updateSize();
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(updateSize) : null;
    ro?.observe(canvas);
    return () => {
      ro?.disconnect();
      gridRef.current = null;
    };
  }, [drawFrame]);

  // Decode the artwork, then draw immediately & run the radial dissolve.
  React.useEffect(() => {
    if (!artworkSrc) return;
    let cancelled = false;
    loadArtPixels(artworkSrc)
      .then((art) => {
        if (cancelled || !art) return;
        if (artNewRef.current) artOldRef.current = artNewRef.current;
        artNewRef.current = art;
        dissolveRef.current = 0;
        dissolveActiveRef.current = true;
        drawFrame(0, performance.now());
        raf.wake();
      })
      .catch(() => {
        console.warn("[MusicPlayer] Failed to decode artwork for dither background.");
      });
    return () => {
      cancelled = true;
    };
  }, [artworkSrc, drawFrame, raf]);

  // Redraw one static frame on theme/color/grain changes even when paused.
  React.useEffect(() => {
    drawFrame(0, performance.now());
    raf.wake();
  }, [isPlaying, isHovered, color, grain, drawFrame, raf]);

  React.useEffect(() => {
    if (shockwaveKey === lastShockKeyRef.current) return;
    lastShockKeyRef.current = shockwaveKey;
    if (propsRef.current.reducedMotion) return;
    shockProgressRef.current = 0;
    shockActiveRef.current = true;
    raf.wake();
  }, [shockwaveKey, raf]);

  React.useEffect(() => {
    return raf.subscribe("dither-bg", drawFrame);
  }, [drawFrame, raf]);

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 h-full w-full"
    />
  );
});

// --- ProgressDots.tsx ---
export interface ProgressDotsProps {
  color: string;
  duration: number;
  isPlaying: boolean;
  isEnded: boolean;
  reducedMotion: boolean;
  getCurrentTime: () => number;
  getBufferedRatio: () => number;
  sampleSpectrum: (dt: number) => { bands: Float32Array; bass: number };
  onSeek: (seconds: number) => void;
  onScrubStateChange?: (scrubbing: boolean, scrubTime: number | null) => void;
  onDisplayTimeTick?: (seconds: number) => void;
  raf: SharedRafController;
}

const EQ_PITCH = 4;
const MAX_EQ_ROWS = 10;
const BAR_HEIGHT = 48;
const BUCKET_COUNT = 6;
const MAX_COLS = 160;

function formatSpokenTime(seconds: number): string {
  const whole = Math.max(0, Math.floor(seconds));
  const mins = Math.floor(whole / 60);
  const secs = whole % 60;
  const mPart = mins === 1 ? "1 minute" : `${mins} minutes`;
  const sPart = secs === 1 ? "1 second" : `${secs} seconds`;
  return `${mPart} ${sPart}`;
}

/** Deterministic ±6% per-column variation so neighboring columns feel organic. */
function seededColJitter(col: number): number {
  const x = Math.sin(col * 12.9898 + 78.233) * 43758.5453;
  const frac = x - Math.floor(x);
  return 0.94 + frac * 0.12;
}

export const ProgressDots = React.memo(function ProgressDots({
  color,
  duration,
  isPlaying,
  isEnded,
  reducedMotion,
  getCurrentTime,
  getBufferedRatio,
  sampleSpectrum,
  onSeek,
  onScrubStateChange,
  onDisplayTimeTick,
  raf,
}: ProgressDotsProps) {
  const wrapRef = React.useRef<HTMLDivElement | null>(null);
  const canvasRef = React.useRef<HTMLCanvasElement | null>(null);

  const [hoverTime, setHoverTime] = React.useState<{ x: number; time: number } | null>(null);
  const [ariaNow, setAriaNow] = React.useState(0);

  // Pre-allocated physics & peak-hold buffers (zero allocations per frame).
  const colHeightsRef = React.useRef<Float32Array>(new Float32Array(MAX_COLS));
  const colVelocitiesRef = React.useRef<Float32Array>(new Float32Array(MAX_COLS));
  const peakHeightsRef = React.useRef<Float32Array>(new Float32Array(MAX_COLS));
  const peakHoldTimersRef = React.useRef<Float32Array>(new Float32Array(MAX_COLS));
  const peakVelsRef = React.useRef<Float32Array>(new Float32Array(MAX_COLS));

  const bucketXRef = React.useRef<Float32Array[]>(
    Array.from({ length: BUCKET_COUNT }, () => new Float32Array(MAX_COLS * (MAX_EQ_ROWS + 2)))
  );
  const bucketYRef = React.useRef<Float32Array[]>(
    Array.from({ length: BUCKET_COUNT }, () => new Float32Array(MAX_COLS * (MAX_EQ_ROWS + 2)))
  );
  const bucketRRef = React.useRef<Float32Array[]>(
    Array.from({ length: BUCKET_COUNT }, () => new Float32Array(MAX_COLS * (MAX_EQ_ROWS + 2)))
  );
  const bucketCountsRef = React.useRef<Int32Array>(new Int32Array(BUCKET_COUNT));

  const displayPosRef = React.useRef(0);
  const snapNextRef = React.useRef(false);
  const mountStartRef = React.useRef<number | null>(null);
  const lastAriaAtRef = React.useRef(0);
  const lastUiSecondRef = React.useRef(-1);

  const pointerHoverXRef = React.useRef<number | null>(null);
  const scrubbingRef = React.useRef(false);
  const scrubRatioRef = React.useRef(0);

  const rippleActiveRef = React.useRef(false);
  const rippleOriginXRef = React.useRef(0);
  const rippleTimeRef = React.useRef(0);

  const cachedSizeRef = React.useRef({ w: 324, cols: 81 });

  const propsRef = React.useRef({
    color,
    duration,
    isPlaying,
    isEnded,
    reducedMotion,
    getCurrentTime,
    getBufferedRatio,
    sampleSpectrum,
    onSeek,
    onScrubStateChange,
    onDisplayTimeTick,
  });
  propsRef.current = {
    color,
    duration,
    isPlaying,
    isEnded,
    reducedMotion,
    getCurrentTime,
    getBufferedRatio,
    sampleSpectrum,
    onSeek,
    onScrubStateChange,
    onDisplayTimeTick,
  };

  const bucketStyles = React.useMemo(() => {
    const [r, g, b] = parseHexRgb(color);
    const alphas = [0.22, 0.34, 0.48, 0.64, 0.80, 0.95];
    return alphas.map((a) => `rgba(${r},${g},${b},${a})`);
  }, [color]);
  const bucketStylesRef = React.useRef(bucketStyles);
  bucketStylesRef.current = bucketStyles;

  const triggerRipple = React.useCallback(
    (originX: number) => {
      if (propsRef.current.reducedMotion) return;
      rippleActiveRef.current = true;
      rippleOriginXRef.current = originX;
      rippleTimeRef.current = 0;
      raf.wake();
    },
    [raf]
  );

  React.useEffect(() => {
    const node = wrapRef.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    const updateSize = () => {
      const w = node.clientWidth || 324;
      const cols = Math.max(8, Math.min(MAX_COLS, Math.floor(w / EQ_PITCH)));
      cachedSizeRef.current = { w, cols };
      raf.wake();
    };
    updateSize();
    const ro = new ResizeObserver(updateSize);
    ro.observe(node);
    return () => ro.disconnect();
  }, [raf]);

  React.useEffect(() => {
    raf.wake();
  }, [isPlaying, isEnded, duration, color, raf]);

  React.useEffect(() => {
    return raf.subscribe("progress-dots", (dt, nowMs) => {
      const canvas = canvasRef.current;
      if (!canvas) return false;
      const ctx = canvas.getContext("2d");
      if (!ctx) return false;

      if (mountStartRef.current === null) mountStartRef.current = nowMs;
      const mountElapsed = nowMs - mountStartRef.current;

      const p = propsRef.current;
      const { w, cols } = cachedSizeRef.current;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const pxW = Math.max(1, Math.round(w * dpr));
      const pxH = Math.max(1, Math.round(BAR_HEIGHT * dpr));
      if (canvas.width !== pxW || canvas.height !== pxH) {
        canvas.width = pxW;
        canvas.height = pxH;
      }

      let stillAnimating = false;
      const dur = p.duration > 0 ? p.duration : 1;
      const trueTime = p.getCurrentTime();
      const trueRatio = p.isEnded ? 1 : Math.min(1, Math.max(0, trueTime / dur));

      const targetRatio = scrubbingRef.current ? scrubRatioRef.current : trueRatio;
      if (snapNextRef.current || scrubbingRef.current) {
        displayPosRef.current = targetRatio;
        snapNextRef.current = false;
      } else {
        const diff = targetRatio - displayPosRef.current;
        if (Math.abs(diff) > 0.0002) {
          displayPosRef.current += diff * Math.min(1, dt * 18);
          stillAnimating = true;
        } else {
          displayPosRef.current = targetRatio;
        }
      }

      if (p.isPlaying) {
        stillAnimating = true;
      }

      const shownSec = Math.floor(displayPosRef.current * (p.duration || 0));
      if (!scrubbingRef.current && shownSec !== lastUiSecondRef.current) {
        lastUiSecondRef.current = shownSec;
        p.onDisplayTimeTick?.(shownSec);
      }
      if (nowMs - lastAriaAtRef.current >= 1000) {
        lastAriaAtRef.current = nowMs;
        setAriaNow(shownSec);
      }

      const { bands } = p.sampleSpectrum(dt);
      const bandCount = bands.length;
      const maxRows = p.reducedMotion ? 2 : MAX_EQ_ROWS;
      const playheadCol = displayPosRef.current * (cols - 1);
      const bufferedCols = p.getBufferedRatio() * (cols - 1);
      const hoverCol =
        pointerHoverXRef.current !== null ? pointerHoverXRef.current / EQ_PITCH - 0.5 : null;

      if (rippleActiveRef.current) {
        rippleTimeRef.current += dt;
        if (rippleTimeRef.current > 1.2) {
          rippleActiveRef.current = false;
        } else {
          stillAnimating = true;
        }
      }

      const totalMountMs = Math.min(400, cols * 4);
      if (mountElapsed < totalMountMs + 220) {
        stillAnimating = true;
      }

      // Per-column spring + peak-hold update.
      const colHeights = colHeightsRef.current;
      const colVels = colVelocitiesRef.current;
      const peakHeights = peakHeightsRef.current;
      const peakHoldTimers = peakHoldTimersRef.current;
      const peakVels = peakVelsRef.current;
      const stiffness = 260;
      const damping = 20;

      for (let c = 0; c < cols; c += 1) {
        let targetH = 0;

        if (p.isPlaying && !p.isEnded) {
          const dist = Math.abs(c - playheadCol);
          if (dist <= 16) {
            // Soft outer-edge taper only; spectrum drives the ragged per-bar heights.
            const u = dist / 12.5;
            const superGauss = Math.exp(-(u * u * u * u));
            // Map each column to distinct frequency bands so neighboring bars move independently.
            const bA = (c * 7) % bandCount;
            const bB = (c * 13 + 5) % bandCount;
            const specVal = Math.max(0.08, bands[bA] * 0.72 + bands[bB] * 0.28);
            // Scale to 86% of maxRows so bars never clip flat against the ceiling.
            targetH = Math.min(maxRows * 0.86, specVal * superGauss * seededColJitter(c) * maxRows * 0.92);
          }
        }

        if (scrubbingRef.current && hoverCol !== null) {
          const hDist = Math.abs(c - hoverCol);
          if (hDist <= 6) {
            targetH = Math.max(targetH, (1 - hDist / 6.5) * maxRows * 0.75);
          }
        }

        const force = (targetH - colHeights[c]) * stiffness - colVels[c] * damping;
        colVels[c] += force * dt;
        colHeights[c] = Math.max(0, colHeights[c] + colVels[c] * dt);

        // Peak-hold dot: holds 200ms at new peak, then falls with gravity.
        if (colHeights[c] >= peakHeights[c]) {
          peakHeights[c] = colHeights[c];
          peakHoldTimers[c] = 0.2;
          peakVels[c] = 0;
        } else if (peakHoldTimers[c] > 0) {
          peakHoldTimers[c] = Math.max(0, peakHoldTimers[c] - dt);
        } else {
          peakVels[c] += 28 * dt;
          peakHeights[c] = Math.max(colHeights[c], peakHeights[c] - peakVels[c] * dt);
        }

        if (
          Math.abs(colVels[c]) > 0.01 ||
          Math.abs(targetH - colHeights[c]) > 0.01 ||
          peakHeights[c] > colHeights[c] + 0.05
        ) {
          stillAnimating = true;
        }
      }

      const counts = bucketCountsRef.current;
      counts.fill(0);

      const baselineY = BAR_HEIGHT - 4;
      const rowStep = 4;
      const offsetX = (w - cols * EQ_PITCH) * 0.5 + EQ_PITCH * 0.5;

      const pushDot = (x: number, y: number, r: number, opacity: number) => {
        if (r <= 0.1 || opacity <= 0.05) return;
        const clamped = Math.max(0.05, Math.min(1, opacity));
        const bucket = Math.min(
          BUCKET_COUNT - 1,
          Math.max(0, Math.round(((clamped - 0.2) / 0.75) * (BUCKET_COUNT - 1)))
        );
        const idx = counts[bucket];
        bucketXRef.current[bucket][idx] = x;
        bucketYRef.current[bucket][idx] = y;
        bucketRRef.current[bucket][idx] = r;
        counts[bucket] = idx + 1;
      };

      for (let c = 0; c < cols; c += 1) {
        const x = offsetX + c * EQ_PITCH;

        const colDelay = Math.min(400, c * 4);
        const mountT = Math.max(0, Math.min(1, (mountElapsed - colDelay) / 180));
        const mountEase = 1 - Math.pow(1 - mountT, 3);
        const mountYOffset = (1 - mountEase) * 8;

        let rippleDy = 0;
        if (rippleActiveRef.current) {
          const tR = rippleTimeRef.current;
          const distPx = Math.abs(x - rippleOriginXRef.current);
          const waveFront = 360 * tR;
          if (distPx <= waveFront + 40) {
            const k = 0.09;
            rippleDy =
              -6 *
              Math.sin(k * (distPx - waveFront)) *
              Math.exp(-tR / 0.4) *
              Math.exp(-Math.max(0, waveFront - distPx) * 0.012);
          }
        }

        let scrubScale = 1;
        if (scrubbingRef.current && hoverCol !== null) {
          const hDist = Math.abs(c - hoverCol);
          if (hDist <= 6) {
            scrubScale = 1 + 0.5 * (1 - hDist / 6);
          }
        }

        // Baseline row: played 0.95 (r=1.0), buffered 0.40, unbuffered 0.22 (r=0.8).
        let baseAlpha = 0.22;
        if (c <= Math.floor(playheadCol)) {
          baseAlpha = 0.95;
        } else if (c === Math.floor(playheadCol) + 1) {
          const frac = playheadCol - Math.floor(playheadCol);
          const restAlpha = c <= bufferedCols ? 0.4 : 0.22;
          baseAlpha = restAlpha + (0.95 - restAlpha) * frac;
        } else if (c <= bufferedCols) {
          baseAlpha = 0.4;
        }

        const isHoverCol = hoverCol !== null && !scrubbingRef.current && Math.round(hoverCol) === c;
        if (isHoverCol) {
          baseAlpha = Math.max(baseAlpha, 0.5);
        }

        const isPlayed = c <= Math.ceil(playheadCol);
        const baseR = (isPlayed ? 1.0 : 0.8) * scrubScale;
        pushDot(x, baselineY + mountYOffset + rippleDy, baseR, baseAlpha * mountEase);

        // Equalizer rows above baseline: lit radius 1.15px, opacity ramps 0.95 -> 0.30.
        const hRows = colHeights[c];
        const wholeRows = Math.floor(hRows);
        const fracRow = hRows - wholeRows;

        for (let rIdx = 1; rIdx <= maxRows; rIdx += 1) {
          const heightFrac = rIdx / maxRows;
          const rampAlpha = 0.95 - heightFrac * (0.95 - 0.3);

          if (rIdx <= wholeRows) {
            pushDot(
              x,
              baselineY - rIdx * rowStep + mountYOffset + rippleDy,
              1.15 * scrubScale,
              rampAlpha * mountEase
            );
          } else if (rIdx === wholeRows + 1 && fracRow > 0.06) {
            // Top dot scales smoothly by fractional height.
            pushDot(
              x,
              baselineY - rIdx * rowStep + mountYOffset + rippleDy,
              1.15 * fracRow * scrubScale,
              rampAlpha * mountEase
            );
          } else if (isHoverCol && rIdx <= 5) {
            pushDot(
              x,
              baselineY - rIdx * rowStep + mountYOffset + rippleDy,
              1.0 * scrubScale,
              0.5 * (1 - rIdx * 0.12) * mountEase
            );
          }
        }

        // Peak-hold dot above active column.
        const peakRow = Math.round(peakHeights[c]);
        if (peakRow > wholeRows + 1 && peakRow <= maxRows) {
          const peakAlpha = 0.95 - (peakRow / maxRows) * (0.95 - 0.3);
          pushDot(
            x,
            baselineY - peakRow * rowStep + mountYOffset + rippleDy,
            1.15 * scrubScale,
            peakAlpha * mountEase
          );
        }
      }

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, w, BAR_HEIGHT);
      const styles = bucketStylesRef.current;

      for (let b = 0; b < BUCKET_COUNT; b += 1) {
        const count = counts[b];
        if (count === 0) continue;
        ctx.fillStyle = styles[b];
        ctx.beginPath();
        const bx = bucketXRef.current[b];
        const by = bucketYRef.current[b];
        const br = bucketRRef.current[b];
        for (let i = 0; i < count; i += 1) {
          const cx = bx[i];
          const cy = by[i];
          const cr = br[i];
          ctx.moveTo(cx + cr, cy);
          ctx.arc(cx, cy, cr, 0, Math.PI * 2);
        }
        ctx.fill();
      }

      return stillAnimating;
    });
  }, [raf]);

  const ratioFromClientX = (clientX: number): { ratio: number; localX: number } => {
    const rect = wrapRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return { ratio: 0, localX: 0 };
    const localX = Math.max(0, Math.min(rect.width, clientX - rect.left));
    return { ratio: localX / rect.width, localX };
  };

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.pointerType === "mouse" && e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    const { ratio, localX } = ratioFromClientX(e.clientX);
    scrubbingRef.current = true;
    scrubRatioRef.current = ratio;
    pointerHoverXRef.current = localX;
    const t = ratio * (duration || 0);
    setHoverTime({ x: localX, time: t });
    onScrubStateChange?.(true, t);
    triggerRipple(localX);
    raf.wake();
  };

  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const { ratio, localX } = ratioFromClientX(e.clientX);
    pointerHoverXRef.current = localX;
    const t = ratio * (duration || 0);
    setHoverTime({ x: localX, time: t });
    if (scrubbingRef.current) {
      scrubRatioRef.current = ratio;
      onScrubStateChange?.(true, t);
    }
    raf.wake();
  };

  const onPointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!scrubbingRef.current) return;
    try {
      if (e.currentTarget.hasPointerCapture(e.pointerId)) {
        e.currentTarget.releasePointerCapture(e.pointerId);
      }
    } catch {
      // Ignore capture release errors.
    }
    const { ratio } = ratioFromClientX(e.clientX);
    scrubbingRef.current = false;
    snapNextRef.current = true;
    const targetSec = ratio * (duration || 0);
    onSeek(targetSec);
    onScrubStateChange?.(false, null);
    raf.wake();
  };

  const onPointerLeave = () => {
    if (!scrubbingRef.current) {
      pointerHoverXRef.current = null;
      setHoverTime(null);
      raf.wake();
    }
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 15 : 5;
    let nextTime: number | null = null;
    if (e.key === "ArrowRight") nextTime = getCurrentTime() + step;
    else if (e.key === "ArrowLeft") nextTime = getCurrentTime() - step;
    else if (e.key === "Home") nextTime = 0;
    else if (e.key === "End") nextTime = duration || 0;
    if (nextTime === null) return;

    e.preventDefault();
    const clamped = Math.max(0, Math.min(duration || 0, nextTime));
    snapNextRef.current = true;
    onSeek(clamped);
    const playheadX = ((clamped / (duration || 1)) * cachedSizeRef.current.w) || 0;
    triggerRipple(playheadX);
  };

  const pillLeft = hoverTime
    ? Math.max(24, Math.min((cachedSizeRef.current.w || 324) - 24, hoverTime.x))
    : 0;

  return (
    <div
      ref={wrapRef}
      role="slider"
      tabIndex={0}
      aria-label="Seek audio"
      aria-valuemin={0}
      aria-valuemax={Math.max(0, Math.round(duration))}
      aria-valuenow={ariaNow}
      aria-valuetext={`${formatSpokenTime(ariaNow)} of ${formatSpokenTime(duration)}`}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={onPointerUp}
      onPointerLeave={onPointerLeave}
      onKeyDown={onKeyDown}
      className="relative h-[48px] w-full cursor-pointer select-none touch-none rounded-lg focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-[3px] focus-visible:outline-white/80"
    >
      <canvas ref={canvasRef} className="block h-full w-full" aria-hidden="true" />
      {hoverTime !== null ? (
        <div
          aria-hidden="true"
          className="pointer-events-none absolute -top-6 -translate-x-1/2 rounded-md border border-white/15 px-1.5 py-0.5 text-[11px] tabular-nums text-white/95"
          style={{
            left: pillLeft,
            backgroundColor: "rgba(20, 20, 20, 0.92)",
            fontFamily: "var(--mp-font-mono, ui-monospace, monospace)",
          }}
        >
          {formatTime(hoverTime.time)}
        </div>
      ) : null}
    </div>
  );
});

// --- PlayPauseMorph.tsx ---
export interface GridDot {
  col: number;
  row: number;
  x: number;
  y: number;
  active: boolean;
  isBar?: boolean;
}

const MORPH_PITCH = 2;
const BASE_R = 0.62;
const SKIP_R = 0.58;

function pointInTriangle(
  px: number,
  py: number,
  ax: number,
  ay: number,
  bx: number,
  by: number,
  cx: number,
  cy: number
): boolean {
  const v0x = cx - ax;
  const v0y = cy - ay;
  const v1x = bx - ax;
  const v1y = by - ay;
  const v2x = px - ax;
  const v2y = py - ay;

  const dot00 = v0x * v0x + v0y * v0y;
  const dot01 = v0x * v1x + v0y * v1y;
  const dot02 = v0x * v2x + v0y * v2y;
  const dot11 = v1x * v1x + v1y * v1y;
  const dot12 = v1x * v2x + v1y * v2y;

  const denom = dot00 * dot11 - dot01 * dot01;
  if (Math.abs(denom) < 1e-6) return false;
  const inv = 1 / denom;
  const u = (dot11 * dot02 - dot01 * dot12) * inv;
  const v = (dot00 * dot12 - dot01 * dot02) * inv;
  return u >= 0 && v >= 0 && u + v <= 1;
}

function buildPlayDots(): GridDot[] {
  const dots: GridDot[] = [];
  for (let row = 0; row < 20; row += 1) {
    for (let col = 0; col < 20; col += 1) {
      const gx = col + 0.5;
      const gy = row + 0.5;
      // Optically centered ~1 dot right on 20x20 lattice.
      if (pointInTriangle(gx, gy, 3.8, 1.2, 3.8, 18.8, 17.8, 10.0)) {
        dots.push({ col, row, x: gx * MORPH_PITCH, y: gy * MORPH_PITCH, active: true });
      }
    }
  }
  return dots;
}

function buildPauseDots(): GridDot[] {
  const dots: GridDot[] = [];
  for (let row = 2; row <= 17; row += 1) {
    for (let col = 0; col < 20; col += 1) {
      if ((col >= 4 && col <= 7) || (col >= 12 && col <= 15)) {
        dots.push({ col, row, x: (col + 0.5) * MORPH_PITCH, y: (row + 0.5) * MORPH_PITCH, active: true });
      }
    }
  }
  return dots;
}

function buildRetryDots(): GridDot[] {
  const dots: GridDot[] = [];
  const cx = 10;
  const cy = 10;
  for (let row = 0; row < 20; row += 1) {
    for (let col = 0; col < 20; col += 1) {
      const gx = col + 0.5;
      const gy = row + 0.5;
      const d = Math.hypot(gx - cx, gy - cy);
      const angle = Math.atan2(gy - cy, gx - cx);
      const onArc = d >= 5.2 && d <= 7.8 && !(angle > -0.9 && angle < -0.15);
      const onHead = pointInTriangle(gx, gy, 14.5, 2.5, 18.0, 7.2, 12.2, 7.2);
      if (onArc || onHead) {
        dots.push({ col, row, x: gx * MORPH_PITCH, y: gy * MORPH_PITCH, active: true });
      }
    }
  }
  return dots;
}

interface PairedParticle {
  sx: number;
  sy: number;
  sa: number;
  ex: number;
  ey: number;
  ea: number;
  targetCol: number;
  perpX: number;
  perpY: number;
  p: number;
  v: number;
  delayMs: number;
}

function pairDotSets(from: GridDot[], to: GridDot[]): PairedParticle[] {
  const a = [...from].sort((u, v) => (u.row !== v.row ? u.row - v.row : u.col - v.col));
  const b = [...to].sort((u, v) => (u.row !== v.row ? u.row - v.row : u.col - v.col));
  const n = Math.max(a.length, b.length);
  const particles: PairedParticle[] = [];

  for (let i = 0; i < n; i += 1) {
    const src = a[i];
    const dst = b[i];

    let sx: number;
    let sy: number;
    let sa: number;
    let ex: number;
    let ey: number;
    let ea: number;
    let targetCol: number;

    if (src && dst) {
      sx = src.x;
      sy = src.y;
      sa = 1;
      ex = dst.x;
      ey = dst.y;
      ea = 1;
      targetCol = dst.col;
    } else if (src && !dst) {
      // Collapse into nearest partner in `b`.
      let best = b[0] ?? src;
      let bestD = Infinity;
      for (const cand of b) {
        const d = Math.hypot(cand.x - src.x, cand.y - src.y);
        if (d < bestD) {
          bestD = d;
          best = cand;
        }
      }
      sx = src.x;
      sy = src.y;
      sa = 1;
      ex = best.x;
      ey = best.y;
      ea = 0;
      targetCol = best.col;
    } else {
      // Spawn from nearest partner in `a`.
      let best = a[0] ?? dst;
      let bestD = Infinity;
      for (const cand of a) {
        const d = Math.hypot(cand.x - dst.x, cand.y - dst.y);
        if (d < bestD) {
          bestD = d;
          best = cand;
        }
      }
      sx = best.x;
      sy = best.y;
      sa = 0;
      ex = dst.x;
      ey = dst.y;
      ea = 1;
      targetCol = dst.col;
    }

    const dx = ex - sx;
    const dy = ey - sy;
    const len = Math.hypot(dx, dy) || 1;
    particles.push({
      sx,
      sy,
      sa,
      ex,
      ey,
      ea,
      targetCol,
      perpX: -dy / len,
      perpY: dx / len,
      p: 0,
      v: 0,
      delayMs: Math.min(150, targetCol * 7),
    });
  }
  return particles;
}

export interface PlayPauseMorphProps {
  isPlaying: boolean;
  isBuffering: boolean;
  isError: boolean;
  color: string;
  reducedMotion: boolean;
  onClick: () => void;
  buttonRef?: React.RefObject<HTMLButtonElement | null>;
  raf: SharedRafController;
}

export const PlayPauseMorph = React.memo(function PlayPauseMorph({
  isPlaying,
  isBuffering,
  isError,
  color,
  reducedMotion,
  onClick,
  buttonRef,
  raf,
}: PlayPauseMorphProps) {
  const canvasRef = React.useRef<HTMLCanvasElement | null>(null);
  const [hovered, setHovered] = React.useState(false);
  const [pressed, setPressed] = React.useState(false);
  const [focused, setFocused] = React.useState(false);

  const playDots = React.useMemo(() => buildPlayDots(), []);
  const pauseDots = React.useMemo(() => buildPauseDots(), []);
  const retryDots = React.useMemo(() => buildRetryDots(), []);

  const targetMode = isError ? "error" : isPlaying ? "pause" : "play";
  const prevModeRef = React.useRef<"play" | "pause" | "error">(targetMode);
  const particlesRef = React.useRef<PairedParticle[]>(
    pairDotSets(
      targetMode === "pause" ? pauseDots : targetMode === "error" ? retryDots : playDots,
      targetMode === "pause" ? pauseDots : targetMode === "error" ? retryDots : playDots
    ).map((pt) => ({ ...pt, p: 1 }))
  );

  const morphStartMsRef = React.useRef(0);
  const morphDirRef = React.useRef<"forward" | "reverse">("forward");
  const hoverProgRef = React.useRef(0);
  const pressScaleRef = React.useRef(1);
  const pressVelRef = React.useRef(0);
  const bufferAngleRef = React.useRef(0);

  const dotColor = color || "#ffffff";
  const squircle64 = React.useMemo(() => getSquirclePath(64, 64, 22, 0.6), []);

  const propsRef = React.useRef({
    hovered,
    pressed,
    isBuffering,
    dotColor,
    reducedMotion,
  });
  propsRef.current = { hovered, pressed, isBuffering, dotColor, reducedMotion };

  // Trigger particle pairing on play <-> pause <-> error state change.
  React.useEffect(() => {
    if (prevModeRef.current === targetMode) return;
    const fromDots =
      prevModeRef.current === "pause"
        ? pauseDots
        : prevModeRef.current === "error"
          ? retryDots
          : playDots;
    const toDots =
      targetMode === "pause" ? pauseDots : targetMode === "error" ? retryDots : playDots;

    morphDirRef.current = targetMode === "pause" ? "forward" : "reverse";
    prevModeRef.current = targetMode;
    particlesRef.current = pairDotSets(fromDots, toDots);
    morphStartMsRef.current = performance.now();
    raf.wake();
  }, [targetMode, playDots, pauseDots, retryDots, raf]);

  const drawCanvas = React.useCallback((dt: number, nowMs: number): boolean => {
    const canvas = canvasRef.current;
    if (!canvas) return false;
    const ctx = canvas.getContext("2d");
    if (!ctx) return false;

    const p = propsRef.current;
    const size = 40;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const px = Math.round(size * dpr);
    if (canvas.width !== px || canvas.height !== px) {
      canvas.width = px;
      canvas.height = px;
    }

    let stillAnimating = false;

    // Hover wave (180ms).
    const hTarget = p.hovered && !p.reducedMotion ? 1 : 0;
    if (Math.abs(hoverProgRef.current - hTarget) > 0.005) {
      hoverProgRef.current += (hTarget - hoverProgRef.current) * Math.min(1, dt / 0.09);
      stillAnimating = true;
    } else {
      hoverProgRef.current = hTarget;
    }

    // Glyph press spring (0.92, stiffness 700, damping 32).
    const sTarget = p.pressed && !p.reducedMotion ? 0.92 : 1;
    const sForce = (sTarget - pressScaleRef.current) * 700 - pressVelRef.current * 32;
    pressVelRef.current += sForce * dt;
    pressScaleRef.current += pressVelRef.current * dt;
    if (Math.abs(pressVelRef.current) > 0.002 || Math.abs(sTarget - pressScaleRef.current) > 0.001) {
      stillAnimating = true;
    } else {
      pressScaleRef.current = sTarget;
      pressVelRef.current = 0;
    }

    if (p.isBuffering) {
      bufferAngleRef.current = (bufferAngleRef.current + (dt / 0.9) * Math.PI * 2) % (Math.PI * 2);
      stillAnimating = true;
    }

    const stiffness = morphDirRef.current === "forward" ? 220 : 200;
    const damping = morphDirRef.current === "forward" ? 22 : 24;
    const elapsedMorph = nowMs - morphStartMsRef.current;

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, size, size);
    ctx.fillStyle = p.dotColor;

    const particles = particlesRef.current;
    const center = size / 2;
    const perDotAlpha = p.isBuffering || hoverProgRef.current > 0.01;

    if (!perDotAlpha) {
      ctx.globalAlpha = 0.94;
      ctx.beginPath();
    }

    for (let i = 0; i < particles.length; i += 1) {
      const pt = particles[i];
      if (p.reducedMotion) {
        pt.p = 1;
        pt.v = 0;
      } else if (elapsedMorph >= pt.delayMs && (pt.p < 0.999 || Math.abs(pt.v) > 0.002)) {
        const force = (1 - pt.p) * stiffness - pt.v * damping;
        pt.v += force * dt;
        pt.p += pt.v * dt;
        stillAnimating = true;
      } else if (elapsedMorph < pt.delayMs) {
        stillAnimating = true;
      } else {
        pt.p = 1;
        pt.v = 0;
      }

      const t = pt.p;
      const arc = Math.sin(Math.PI * Math.max(0, Math.min(1, t))) * 3;
      const rawX = pt.sx + (pt.ex - pt.sx) * t + pt.perpX * arc;
      const rawY = pt.sy + (pt.ey - pt.sy) * t + pt.perpY * arc;

      const x = center + (rawX - center) * pressScaleRef.current;
      const y = center + (rawY - center) * pressScaleRef.current;

      const activeScale = pt.sa + (pt.ea - pt.sa) * Math.max(0, Math.min(1, t));
      const arcGrow = 1 + 0.25 * Math.sin(Math.PI * Math.max(0, Math.min(1, t)));

      const distFromCenter = Math.hypot(rawX - center, rawY - center) / 20;
      const wave = Math.max(0, Math.min(1, hoverProgRef.current * 1.4 - distFromCenter * 0.4));
      const r = BASE_R * activeScale * arcGrow * (1 + 0.08 * wave);

      if (r <= 0.08) continue;

      if (perDotAlpha) {
        let alpha = 0.94 + 0.06 * wave;
        if (p.isBuffering && distFromCenter > 0.45) {
          const angle = Math.atan2(rawY - center, rawX - center);
          const diff = Math.cos(angle - bufferAngleRef.current);
          alpha = 0.4 + 0.6 * Math.max(0, diff);
        }
        ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
      } else {
        ctx.moveTo(x + r, y);
        ctx.arc(x, y, r, 0, Math.PI * 2);
      }
    }

    if (!perDotAlpha) {
      ctx.fill();
    }
    ctx.globalAlpha = 1;

    return stillAnimating;
  }, []);

  // Synchronous draw on mount so button is never empty on first paint.
  React.useLayoutEffect(() => {
    drawCanvas(0, performance.now());
  }, [drawCanvas, color]);

  React.useEffect(() => {
    raf.wake();
  }, [hovered, pressed, isBuffering, color, raf]);

  React.useEffect(() => {
    return raf.subscribe("play-pause-dots", drawCanvas);
  }, [drawCanvas, raf]);

  const bezelId = React.useId().replace(/:/g, "");

  return (
    <div
      className="relative h-[64px] w-[64px]"
      style={{ filter: "drop-shadow(0 10px 20px rgba(0, 0, 0, 0.65))" }}
    >
      <SquircleFocusRing size={64} radius={22} visible={focused} />
      <motion.button
        ref={buttonRef}
        type="button"
        onClick={onClick}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => {
          setHovered(false);
          setPressed(false);
        }}
        onPointerDown={() => setPressed(true)}
        onPointerUp={() => setPressed(false)}
        onPointerCancel={() => setPressed(false)}
        onFocus={(e) => {
          try {
            setFocused(e.currentTarget.matches(":focus-visible"));
          } catch {
            setFocused(true);
          }
        }}
        onBlur={() => setFocused(false)}
        aria-label={isError ? "Retry playback" : isPlaying ? "Pause" : "Play"}
        animate={isError && !reducedMotion ? { x: [0, -4, 4, -4, 4, 0] } : { x: 0 }}
        transition={isError ? { duration: 0.34, ease: "easeInOut" } : undefined}
        whileTap={
          reducedMotion
            ? undefined
            : { scale: 0.95, transition: { type: "spring", stiffness: 700, damping: 32 } }
        }
        className="relative flex h-[64px] w-[64px] cursor-pointer items-center justify-center focus:outline-none"
        style={{
          background: hovered
            ? "radial-gradient(120% 90% at 50% 0%, rgba(255,255,255,0.16) 0%, rgba(255,255,255,0.05) 55%, rgba(0,0,0,0.45) 100%), #161618"
            : "radial-gradient(120% 90% at 50% 0%, rgba(255,255,255,0.11) 0%, rgba(255,255,255,0.03) 55%, rgba(0,0,0,0.45) 100%), #121214",
          boxShadow:
            "inset 0 1px 1px rgba(255, 255, 255, 0.14), inset 0 -2px 5px rgba(0, 0, 0, 0.65)",
          clipPath: `path('${squircle64}')`,
          WebkitClipPath: `path('${squircle64}')`,
        }}
      >
        <svg
          aria-hidden="true"
          viewBox="0 0 64 64"
          className="pointer-events-none absolute inset-0 h-full w-full"
          fill="none"
        >
          <defs>
            <linearGradient id={`${bezelId}-bezel`} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="rgba(255, 255, 255, 0.34)" />
              <stop offset="50%" stopColor="rgba(255, 255, 255, 0.08)" />
              <stop offset="100%" stopColor="rgba(255, 255, 255, 0.03)" />
            </linearGradient>
          </defs>
          <path
            d={squircle64}
            stroke={`url(#${bezelId}-bezel)`}
            strokeWidth={2}
            vectorEffect="non-scaling-stroke"
          />
        </svg>
        <canvas ref={canvasRef} className="relative h-[40px] w-[40px]" aria-hidden="true" />
      </motion.button>
    </div>
  );
});

function buildSkipDots(direction: "prev" | "next"): GridDot[] {
  const dots: GridDot[] = [];
  for (let row = 0; row < 16; row += 1) {
    for (let col = 0; col < 16; col += 1) {
      const gx = col + 0.5;
      const gy = row + 0.5;
      const inBar =
        direction === "prev"
          ? col >= 2 && col <= 3 && row >= 2 && row <= 13
          : col >= 12 && col <= 13 && row >= 2 && row <= 13;
      const inTri =
        direction === "prev"
          ? pointInTriangle(gx, gy, 5.2, 8.0, 14.0, 2.2, 14.0, 13.8)
          : pointInTriangle(gx, gy, 10.8, 8.0, 2.0, 2.2, 2.0, 13.8);
      if (inBar || inTri) {
        dots.push({
          col,
          row,
          x: gx * MORPH_PITCH,
          y: gy * MORPH_PITCH,
          active: true,
          isBar: inBar,
        });
      }
    }
  }
  return dots;
}

export const SkipDotButton = React.memo(function SkipDotButton({
  direction,
  disabled,
  reducedMotion,
  onClick,
  raf,
}: {
  direction: "prev" | "next";
  disabled: boolean;
  reducedMotion: boolean;
  onClick: () => void;
  raf: SharedRafController;
}) {
  const canvasRef = React.useRef<HTMLCanvasElement | null>(null);
  const [hovered, setHovered] = React.useState(false);
  const [pressed, setPressed] = React.useState(false);
  const [focused, setFocused] = React.useState(false);

  const dots = React.useMemo(() => buildSkipDots(direction), [direction]);
  const squircle52 = React.useMemo(() => getSquirclePath(52, 52, 18, 0.6), []);

  const pressShiftRef = React.useRef(0);
  const pressVelRef = React.useRef(0);
  const clickAnimElapsedRef = React.useRef<number | null>(null);

  const propsRef = React.useRef({ direction, disabled, hovered, pressed, reducedMotion });
  propsRef.current = { direction, disabled, hovered, pressed, reducedMotion };

  const drawCanvas = React.useCallback(
    (dt: number): boolean => {
      const canvas = canvasRef.current;
      if (!canvas) return false;
      const ctx = canvas.getContext("2d");
      if (!ctx) return false;

      const p = propsRef.current;
      const size = 32;
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const px = Math.round(size * dpr);
      if (canvas.width !== px || canvas.height !== px) {
        canvas.width = px;
        canvas.height = px;
      }

      let stillAnimating = false;
      const sign = p.direction === "next" ? 1 : -1;

      // Press 3px shift spring.
      const shiftTarget = p.pressed && !p.disabled && !p.reducedMotion ? sign * 3 : 0;
      const force = (shiftTarget - pressShiftRef.current) * 520 - pressVelRef.current * 28;
      pressVelRef.current += force * dt;
      pressShiftRef.current += pressVelRef.current * dt;
      if (Math.abs(pressVelRef.current) > 0.01 || Math.abs(shiftTarget - pressShiftRef.current) > 0.01) {
        stillAnimating = true;
      } else {
        pressShiftRef.current = shiftTarget;
        pressVelRef.current = 0;
      }

      // Click 260ms triangle slide (6px in direction while fading to 30%, then returning).
      let triSlide = 0;
      let triAlphaMul = 1;
      if (clickAnimElapsedRef.current !== null && !p.reducedMotion) {
        clickAnimElapsedRef.current += dt;
        const t = clickAnimElapsedRef.current / 0.26;
        if (t >= 1) {
          clickAnimElapsedRef.current = null;
        } else {
          const wave = Math.sin(Math.PI * t);
          triSlide = sign * 6 * wave;
          triAlphaMul = 1 - 0.7 * wave;
          stillAnimating = true;
        }
      }

      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size, size);
      ctx.fillStyle = "#ffffff";

      const baseAlpha = p.disabled ? 0.25 : p.hovered ? 0.9 : 0.52;

      // Batch into at most 2 fill() calls (bar + triangle).
      ctx.globalAlpha = baseAlpha;
      ctx.beginPath();
      for (let i = 0; i < dots.length; i += 1) {
        const d = dots[i];
        if (!d.isBar) continue;
        const colStagger = 1 - Math.min(0.4, d.col * 0.03);
        const x = d.x + pressShiftRef.current * colStagger;
        ctx.moveTo(x + SKIP_R, d.y);
        ctx.arc(x, d.y, SKIP_R, 0, Math.PI * 2);
      }
      ctx.fill();

      ctx.globalAlpha = baseAlpha * triAlphaMul;
      ctx.beginPath();
      for (let i = 0; i < dots.length; i += 1) {
        const d = dots[i];
        if (d.isBar) continue;
        const colStagger = 1 - Math.min(0.4, d.col * 0.03);
        const x = d.x + pressShiftRef.current * colStagger + triSlide;
        ctx.moveTo(x + SKIP_R, d.y);
        ctx.arc(x, d.y, SKIP_R, 0, Math.PI * 2);
      }
      ctx.fill();
      ctx.globalAlpha = 1;

      return stillAnimating;
    },
    [dots]
  );

  React.useLayoutEffect(() => {
    drawCanvas(0);
  }, [drawCanvas, disabled, hovered]);

  React.useEffect(() => {
    raf.wake();
  }, [disabled, hovered, pressed, raf]);

  React.useEffect(() => {
    return raf.subscribe(`skip-dots-${direction}`, (dt) => drawCanvas(dt));
  }, [direction, drawCanvas, raf]);

  return (
    <div className="relative h-[52px] w-[52px]">
      <SquircleFocusRing size={52} radius={18} visible={focused} />
      <button
        type="button"
        disabled={disabled}
        onClick={() => {
          if (disabled) return;
          clickAnimElapsedRef.current = 0;
          raf.wake();
          onClick();
        }}
        onMouseEnter={() => setHovered(true)}
        onMouseLeave={() => {
          setHovered(false);
          setPressed(false);
        }}
        onPointerDown={() => setPressed(true)}
        onPointerUp={() => setPressed(false)}
        onPointerCancel={() => setPressed(false)}
        onFocus={(e) => {
          try {
            setFocused(e.currentTarget.matches(":focus-visible"));
          } catch {
            setFocused(true);
          }
        }}
        onBlur={() => setFocused(false)}
        aria-label={direction === "next" ? "Next track" : "Previous track"}
        className="relative flex h-[52px] w-[52px] cursor-pointer items-center justify-center transition-colors duration-150 focus:outline-none disabled:cursor-not-allowed"
        style={{
          backgroundColor: !disabled && hovered ? "rgba(255, 255, 255, 0.06)" : "transparent",
          clipPath: `path('${squircle52}')`,
          WebkitClipPath: `path('${squircle52}')`,
        }}
      >
        <canvas ref={canvasRef} className="h-[32px] w-[32px]" aria-hidden="true" />
      </button>
    </div>
  );
});

// --- MusicPlayer.tsx ---
/** Rolling time readout: only the changing character slides 6px vertically (220ms ease-out). */
export function RollingTime({
  seconds,
  instant,
  reducedMotion,
}: {
  seconds: number;
  instant: boolean;
  reducedMotion: boolean;
}) {
  const formatted = formatTime(seconds);
  const chars = formatted.split("");

  if (instant || reducedMotion) {
    return (
      <span
        className="inline-flex tabular-nums"
        style={{ fontFamily: "var(--mp-font-body, 'Inter', system-ui, sans-serif)" }}
      >
        {formatted}
      </span>
    );
  }

  return (
    <span
      className="inline-flex tabular-nums"
      style={{ fontFamily: "var(--mp-font-body, 'Inter', system-ui, sans-serif)" }}
    >
      {chars.map((char, idx) => {
        const slotKey = chars.length - idx;
        return (
          <span key={slotKey} className="relative inline-block h-[1.25em] overflow-hidden align-top">
            <AnimatePresence mode="popLayout" initial={false}>
              <motion.span
                key={`${slotKey}-${char}`}
                initial={{ y: 6, opacity: 0 }}
                animate={{ y: 0, opacity: 1 }}
                exit={{ y: -6, opacity: 0 }}
                transition={{ duration: 0.22, ease: [0.23, 1, 0.32, 1] }}
                className="inline-block"
              >
                {char}
              </motion.span>
            </AnimatePresence>
          </span>
        );
      })}
    </span>
  );
}

/** Overflowing title marquee via WAAPI: 1.5s delay, ~28px/s, 2s pauses, 16px edge fade. */
export function TitleText({
  text,
  trackKey,
  reducedMotion,
}: {
  text: string;
  trackKey: string;
  reducedMotion: boolean;
}) {
  const outerRef = React.useRef<HTMLDivElement | null>(null);
  const innerRef = React.useRef<HTMLDivElement | null>(null);
  const [overflowPx, setOverflowPx] = React.useState(0);

  React.useLayoutEffect(() => {
    const outer = outerRef.current;
    const inner = innerRef.current;
    if (!outer || !inner) return;
    const diff = Math.max(0, inner.scrollWidth - outer.clientWidth);
    setOverflowPx(diff > 2 ? diff : 0);
  }, [text, trackKey]);

  React.useEffect(() => {
    const inner = innerRef.current;
    if (!inner || overflowPx <= 0 || reducedMotion) return;

    const travelMs = (overflowPx / 28) * 1000;
    const totalMs = 1500 + travelMs + 2000 + travelMs + 2000;
    const t1 = 1500 / totalMs;
    const t2 = (1500 + travelMs) / totalMs;
    const t3 = (1500 + travelMs + 2000) / totalMs;
    const t4 = (1500 + travelMs + 2000 + travelMs) / totalMs;

    const anim = inner.animate(
      [
        { transform: "translateX(0px)", offset: 0 },
        { transform: "translateX(0px)", offset: t1 },
        { transform: `translateX(-${overflowPx}px)`, offset: t2 },
        { transform: `translateX(-${overflowPx}px)`, offset: t3 },
        { transform: "translateX(0px)", offset: t4 },
        { transform: "translateX(0px)", offset: 1 },
      ],
      { duration: totalMs, iterations: Infinity, easing: "linear" }
    );
    return () => anim.cancel();
  }, [overflowPx, reducedMotion]);

  const words = text.split(" ");

  return (
    <div
      ref={outerRef}
      className="relative w-full overflow-hidden"
      style={
        overflowPx > 0 && !reducedMotion
          ? {
              maskImage:
                "linear-gradient(to right, transparent 0, #000 16px, #000 calc(100% - 16px), transparent 100%)",
              WebkitMaskImage:
                "linear-gradient(to right, transparent 0, #000 16px, #000 calc(100% - 16px), transparent 100%)",
            }
          : undefined
      }
    >
      <div
        ref={innerRef}
        className={
          reducedMotion
            ? "truncate"
            : overflowPx > 0
              ? "inline-block whitespace-nowrap"
              : "whitespace-normal"
        }
        style={{
          fontFamily: "var(--mp-font-title, 'Instrument Serif', Georgia, serif)",
          fontSize: 24,
          lineHeight: 1.0,
          letterSpacing: "-0.015em",
          fontWeight: 400,
          color: "#ffffff",
        }}
      >
        {words.map((word, idx) => (
          <motion.span
            key={`${trackKey}-w-${idx}`}
            initial={reducedMotion ? { opacity: 0 } : { opacity: 0, y: 8, filter: "blur(6px)" }}
            animate={reducedMotion ? { opacity: 1 } : { opacity: 1, y: 0, filter: "blur(0px)", transitionEnd: { filter: "none" } }}
            exit={reducedMotion ? { opacity: 0 } : { opacity: 0, y: -8, filter: "blur(6px)" }}
            transition={{
              duration: reducedMotion ? 0.16 : 0.42,
              delay: reducedMotion ? 0 : idx * 0.03,
              ease: [0.23, 1, 0.32, 1],
            }}
            className="inline-block"
          >
            {word}
            {idx < words.length - 1 ? "\u00A0" : ""}
          </motion.span>
        ))}
      </div>
    </div>
  );
}

