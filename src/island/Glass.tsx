import { type CSSProperties, createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { cn } from "../lib/format";
import { useIsland, type ScreenFrame, type Wallpaper } from "../store/island";

/**
 * Liquid glass, after https://21st.dev/@suraj-xd/components/liquid-glass:
 * a blurred, saturated backdrop, a dark tint for legible text, and a bright
 * rim where light catches the edge.
 *
 * The backdrop is the wallpaper, not the live desktop: the webview cannot
 * see behind its window, and Windows' acrylic only frosts whole window
 * rectangles. Rust sends the wallpaper and where the window sits on the
 * monitor; it is blurred once into a small texture here, and each glass
 * surface shows the part of it that lies under that surface on screen.
 */

/** Texture scale against the monitor: smaller is softer and cheaper. */
const SCALE = 0.25;
/** How much of the blurred wallpaper covers the screen behind; the rest
 *  lets the real windows show faintly through. Windows shows even a small
 *  gap far more strongly than its share, and text behind text is hard to
 *  read, so the open panel is solid; only the small pill shows a little. */
export const VEIL_OPEN = 1;
export const VEIL_PILL = 0.9;
/** In texture pixels; on screen this is four times wider. */
const BLUR = 9;

/** Average brightness of the island after tinting, out of 255. Text on it
 *  stays legible on any wallpaper. */
const TARGET = 50;
const TINT_RGB = 16;

type Texture = { url: string; tint: number };

/** Draw the wallpaper as Windows places it on a monitor of w x h CSS px,
 *  blurred, and return it as an image URL with the tint to lay over it. */
async function texture(wp: Wallpaper, w: number, h: number): Promise<Texture | null> {
  const cw = Math.max(1, Math.round(w * SCALE));
  const ch = Math.max(1, Math.round(h * SCALE));
  const flat = document.createElement("canvas");
  flat.width = cw;
  flat.height = ch;
  const f = flat.getContext("2d");
  if (!f) return null;
  f.fillStyle = wp.color;
  f.fillRect(0, 0, cw, ch);
  if (wp.src) {
    const img = new Image();
    img.src = wp.src;
    try {
      await img.decode();
    } catch {
      return null;
    }
    const { naturalWidth: iw, naturalHeight: ih } = img;
    // Center and tile show the picture at its own pixel size.
    const native = SCALE / devicePixelRatio;
    if (wp.fit === "tile") {
      const tw = iw * native;
      const th = ih * native;
      for (let y = 0; y < ch; y += th)
        for (let x = 0; x < cw; x += tw) f.drawImage(img, x, y, tw, th);
    } else {
      const s =
        wp.fit === "contain"
          ? Math.min(cw / iw, ch / ih)
          : wp.fit === "center"
            ? native
            : Math.max(cw / iw, ch / ih);
      const [dw, dh] = wp.fit === "stretch" ? [cw, ch] : [iw * s, ih * s];
      f.drawImage(img, (cw - dw) / 2, (ch - dh) / 2, dw, dh);
    }
  }
  const out = document.createElement("canvas");
  out.width = cw;
  out.height = ch;
  const o = out.getContext("2d");
  if (!o) return null;
  o.filter = `blur(${BLUR}px) saturate(1.9) brightness(0.72)`;
  // Overscan, so the blur does not fade the edges to transparent.
  const m = BLUR * 2;
  o.drawImage(flat, -m, -m, cw + m * 2, ch + m * 2);
  // Bright wallpapers get a deeper tint; dark ones let more colour through.
  // Measured near the top, where the island usually sits.
  const probe = document.createElement("canvas");
  probe.width = probe.height = 1;
  const p = probe.getContext("2d");
  let tint = 0.6;
  if (p) {
    p.drawImage(out, 0, 0, cw, Math.ceil(ch / 3), 0, 0, 1, 1);
    const [r, g, b] = p.getImageData(0, 0, 1, 1).data;
    const l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    tint = l <= TARGET ? 0.45 : Math.min(0.62, Math.max(0.45, (l - TARGET) / (l - TINT_RGB)));
  }
  return { url: out.toDataURL("image/jpeg", 0.9), tint };
}

type Ctx = {
  tex: Texture | null;
  frame: ScreenFrame | null;
  register: (el: HTMLElement | null) => void;
};
const GlassContext = createContext<Ctx>({
  tex: null,
  frame: null,
  register: () => {},
});

/** Holds the texture and keeps every glass surface lined up with it. Call
 *  the returned `align` whenever a surface moves (each animation frame). */
export function useGlass(on: boolean) {
  const wallpaper = useIsland((s) => s.wallpaper);
  const frame = useIsland((s) => s.screenFrame);
  const [tex, setTex] = useState<Texture | null>(null);
  const w = frame?.w ?? 0;
  const h = frame?.h ?? 0;

  useEffect(() => {
    if (!on || !wallpaper || !w || !h) return setTex(null);
    let live = true;
    texture(wallpaper, w, h).then((t) => live && setTex(t));
    return () => {
      live = false;
    };
  }, [on, wallpaper, w, h]);

  const els = useRef(new Set<HTMLElement>());
  const frameRef = useRef(frame);
  frameRef.current = frame;
  // Motion reports a frame before it writes the new size to the page, so
  // measure once its frame is done.
  const queued = useRef(false);
  const align = useCallback(() => {
    if (queued.current) return;
    queued.current = true;
    queueMicrotask(() => {
      queued.current = false;
      const fr = frameRef.current;
      if (!fr) return;
      for (const el of els.current) {
        const r = el.getBoundingClientRect();
        el.style.backgroundPosition = `${-(fr.x + r.left)}px ${-(fr.y + r.top)}px`;
      }
    });
  }, []);
  const register = useCallback(
    (el: HTMLElement | null) => {
      if (!el) return;
      els.current.add(el);
      align();
    },
    [align],
  );
  // Surfaces that unmount leave the set on their next alignment.
  useEffect(() => {
    for (const el of els.current) if (!el.isConnected) els.current.delete(el);
    align();
  });

  const ctx: Ctx = { tex: on ? tex : null, frame, register };
  return { ctx, align, Provider: GlassContext.Provider };
}

/** The fill of one island surface: glass, or the plain black island. */
export function GlassFill({ on }: { on: boolean }) {
  const { tex, frame, register } = useContext(GlassContext);
  if (!on) {
    return (
      <div className="absolute inset-0 rounded-[inherit] bg-island shadow-[inset_0_0_0_1px_var(--color-hairline)]" />
    );
  }
  return (
    <>
      <div
        ref={register}
        className={cn("absolute inset-0 rounded-[inherit]", !tex && "bg-island")}
        style={
          tex && frame
            ? {
                backgroundImage: `url(${tex.url})`,
                backgroundSize: `${frame.w}px ${frame.h}px`,
                backgroundRepeat: "no-repeat",
                opacity: "var(--glass-veil)",
                transition: "opacity 0.3s ease",
              }
            : undefined
        }
      />
      <div
        className="glass-surface absolute inset-0 rounded-[inherit]"
        style={{ "--glass-tint": tex?.tint ?? 0.6 } as CSSProperties}
      />
    </>
  );
}
