import { Music, Play } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useRef } from "react";
import { cn } from "../lib/format";
import { commands, onPeak } from "../lib/bridge";
import { useArtPalette } from "../lib/hooks";
import { useIsland } from "../store/island";
import { Player } from "./player/Player";

/** Album art. The same layoutId in compact and expanded views lets the art
 *  grow from the pill into the panel instead of fading. */
function Art({ src, size, radius }: { src: string | null; size: number; radius: number }) {
  return (
    <motion.div
      layoutId="art"
      className="shrink-0 overflow-hidden bg-raised-2"
      style={{ width: size, height: size, borderRadius: radius }}
    >
      {src ? (
        <img src={src} alt="" draggable={false} className="size-full object-cover" />
      ) : (
        <div className="grid size-full place-items-center text-fg-muted">
          <Music size={size > 32 ? 20 : 12} strokeWidth={1.5} />
        </div>
      )}
    </motion.div>
  );
}

/* ---------- Compact ---------- */

export function MediaCompact() {
  const media = useIsland((s) => s.media);
  const palette = useArtPalette(media?.art ?? null);
  if (!media) return null;
  return (
    <div className="flex h-full items-center justify-between pr-3 pl-1.5">
      <Art src={media.art} size={20} radius={10} />
      <Waveform color={palette?.light ?? "var(--color-fg-2)"} />
    </div>
  );
}

/** The media pill's background in the song's color, over the glass or the
 *  black island. Keeps the last color while it fades out, and eases from one
 *  song's color to the next. */
export function MediaWash({ on }: { on: boolean }) {
  const art = useIsland((s) => s.media?.art ?? null);
  const palette = useArtPalette(art);
  const last = useRef<string | null>(null);
  if (palette) last.current = palette.deep;
  const shown = on && !!palette;
  return (
    <div
      aria-hidden
      className={cn(
        "absolute inset-0 transition-[opacity,background-color] duration-500 ease-out",
        shown ? "opacity-90" : "opacity-0",
      )}
      style={{ backgroundColor: last.current ?? undefined }}
    >
      {/* A little light on the left, under the art, and depth on the right. */}
      <div
        className="absolute inset-0"
        style={{
          background:
            "linear-gradient(90deg, rgb(255 255 255 / 0.08), transparent 45%, rgb(0 0 0 / 0.28))",
        }}
      />
    </div>
  );
}

/** Four bars driven by the real output level: fast rise, slower fall. Set
 *  directly on each meter reading, with no CSS transition: a transition
 *  restarted on every reading keeps the transparent window redrawing at
 *  the display's full frame rate. */
function Waveform({ color }: { color: string }) {
  const bars = useRef<(HTMLSpanElement | null)[]>([]);

  useEffect(() => {
    const shape = [0.55, 1, 0.75, 0.45];
    let level = 0;
    return onPeak((peak) => {
      // Falls as fast as before at the meter's 15 readings a second.
      level = Math.max(peak, level * 0.62);
      const base = Math.min(1, Math.sqrt(level) * 1.4);
      bars.current.forEach((el, i) => {
        if (!el) return;
        const jitter = 0.75 + Math.random() * 0.5;
        const v = Math.max(0.18, Math.min(1, base * shape[i] * jitter));
        el.style.transform = `scaleY(${v.toFixed(3)})`;
      });
    });
  }, []);

  return (
    <span className="flex h-4 items-center gap-0.5" aria-hidden>
      {[0, 1, 2, 3].map((i) => (
        <span
          key={i}
          ref={(el) => {
            bars.current[i] = el;
          }}
          className="h-4 w-[3px] rounded-full will-change-transform"
          style={{ background: color, transform: "scaleY(0.18)" }}
        />
      ))}
    </span>
  );
}

/** Art in the split bubble, when another activity holds the main pill. */
export function MediaBubble() {
  const art = useIsland((s) => s.media?.art ?? null);
  return (
    <div className="size-5 overflow-hidden rounded-full bg-raised-2">
      {art ? (
        <img src={art} alt="" draggable={false} className="size-full object-cover" />
      ) : (
        <div className="grid size-full place-items-center text-fg-muted">
          <Music size={12} strokeWidth={1.5} />
        </div>
      )}
    </div>
  );
}

/* ---------- Expanded: the player card on the home panel ---------- */

/** The player on the home panel: the dither player while something has a
 *  media session, else a prompt to start something. */
export function MediaCard() {
  const media = useIsland((s) => s.media);
  if (!media?.hasSession) return <NothingPlaying />;
  return <Player media={media} />;
}

/** Players worth offering when nothing is playing, in order of preference. */
const PLAYERS = ["Spotify", "Apple Music", "YouTube Music", "Amazon Music", "Media Player", "VLC media player"];

function NothingPlaying() {
  const apps = useIsland((s) => s.apps);
  const player = PLAYERS.map((p) => apps.find((a) => a.name.toLowerCase() === p.toLowerCase())).find(Boolean);
  return (
    <div className="flex items-center gap-3 rounded-[20px] bg-raised p-4 shadow-[inset_0_0_0_1px_var(--color-hairline)]">
      <div className="grid size-12 shrink-0 place-items-center rounded-[12px] bg-gradient-to-br from-raised-3 to-raised-2 text-fg-2">
        <Music size={20} strokeWidth={1.5} />
      </div>
      <div className="min-w-0 flex-1">
        <div className="text-14 font-medium text-fg">Nothing playing</div>
        <div className="truncate text-12 text-fg-muted">Play music in any app</div>
      </div>
      {player && (
        <button
          type="button"
          onClick={() => commands.appActivate(player.id, false)}
          className="flex h-8 shrink-0 items-center gap-1.5 rounded-full bg-raised-3 pr-3.5 pl-3 text-13 text-fg transition-[background-color,scale] duration-150 ease-out hover:bg-raised-3/70 active:scale-[0.97]"
        >
          <Play size={14} strokeWidth={1.5} fill="currentColor" />
          {player.name}
        </button>
      )}
    </div>
  );
}
