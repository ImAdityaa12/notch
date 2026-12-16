import { Music, Pause, Play, SkipBack, SkipForward } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useRef, type MouseEvent } from "react";
import { IconButton } from "../island/ui";
import { commands, onPeak } from "../lib/bridge";
import { clock, cn } from "../lib/format";
import { useArtColor, useNow } from "../lib/hooks";
import { useIsland, type Media } from "../store/island";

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
  const color = useArtColor(media?.art ?? null);
  if (!media) return null;
  return (
    <div className="flex h-full items-center justify-between pr-3 pl-2">
      <Art src={media.art} size={20} radius={6} />
      <Waveform color={color ?? "var(--color-fg-2)"} />
    </div>
  );
}

/** Four bars driven by the real output level: fast rise, slower fall. */
function Waveform({ color }: { color: string }) {
  const bars = useRef<(HTMLSpanElement | null)[]>([]);

  useEffect(() => {
    const shape = [0.55, 1, 0.75, 0.45];
    let level = 0;
    return onPeak((peak) => {
      level = Math.max(peak, level * 0.75);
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
          className="h-4 w-[3px] rounded-full transition-transform duration-100 ease-linear"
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

/** The player. Album art sets the mood: a blurred copy of it fills the card
 *  and its color carries into the progress bar and the level bars. */
export function MediaCard() {
  const media = useIsland((s) => s.media);
  const color = useArtColor(media?.art ?? null);
  const now = useNow(250, !!media?.playing);
  if (!media?.hasSession) return <NothingPlaying />;

  const position = media.playing
    ? Math.min(media.durationMs, media.positionMs + Math.max(0, now - media.updatedAtMs))
    : media.positionMs;

  const toggle = () => {
    // Show the change at once; the next media event confirms it.
    const s = useIsland.getState();
    if (s.media) s.set({ media: { ...s.media, playing: !s.media.playing } });
    commands.media("toggle");
  };

  const tint = color ?? "rgb(238 240 245 / 0.6)";

  return (
    <div className="relative overflow-hidden rounded-[20px] bg-raised shadow-[inset_0_0_0_1px_var(--color-hairline)]">
      {media.art && (
        <img
          src={media.art}
          alt=""
          aria-hidden
          draggable={false}
          className="pointer-events-none absolute inset-0 size-full scale-150 object-cover opacity-45 blur-2xl saturate-150"
        />
      )}
      <div
        aria-hidden
        className="pointer-events-none absolute inset-0"
        style={{
          background: `radial-gradient(120% 90% at 0% 0%, ${color ?? "transparent"} 0%, transparent 55%), linear-gradient(180deg, rgb(0 0 0 / 0.15), rgb(0 0 0 / 0.6))`,
          opacity: color ? 0.9 : 1,
        }}
      />
      <div className="relative flex flex-col gap-3 p-4">
        <div className="flex items-center gap-3">
          <div
            className="shrink-0 rounded-[12px]"
            style={{ boxShadow: `0 10px 28px -10px ${tint}` }}
          >
            <Art src={media.art} size={64} radius={12} />
          </div>
          <div className="min-w-0 flex-1">
            <div className="truncate text-16 font-medium text-fg">
              {media.title || "Unknown title"}
            </div>
            <div className="truncate text-13 text-fg-2">{media.artist || media.album || "\u00a0"}</div>
            <div className="mt-1 flex items-center gap-1.5 text-12 text-fg-muted">
              {media.playing && <span className="size-1.5 rounded-full bg-live" />}
              <span className="truncate">{media.app || "Media"}</span>
            </div>
          </div>
          {media.playing && <Waveform color={tint} />}
        </div>

        {media.durationMs > 0 && <Scrubber media={media} position={position} color={color} />}

        <div className="flex items-center justify-center gap-4">
          <IconButton
            label="Previous"
            className="size-9 rounded-full"
            disabled={!media.canPrev}
            onClick={() => commands.media("prev")}
          >
            <SkipBack size={18} strokeWidth={1.5} fill="currentColor" />
          </IconButton>
          <button
            type="button"
            aria-label={media.playing ? "Pause" : "Play"}
            title={media.playing ? "Pause" : "Play"}
            onClick={toggle}
            className="grid size-11 place-items-center rounded-full bg-fg text-island shadow-[0_6px_20px_-6px_rgb(255_255_255/0.35)] transition-[background-color,scale] duration-150 ease-out hover:bg-white active:scale-[0.95]"
          >
            {media.playing ? (
              <Pause size={18} strokeWidth={1.5} fill="currentColor" />
            ) : (
              <Play size={18} strokeWidth={1.5} fill="currentColor" className="translate-x-px" />
            )}
          </button>
          <IconButton
            label="Next"
            className="size-9 rounded-full"
            disabled={!media.canNext}
            onClick={() => commands.media("next")}
          >
            <SkipForward size={18} strokeWidth={1.5} fill="currentColor" />
          </IconButton>
        </div>
      </div>
    </div>
  );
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
          onClick={() => commands.appLaunch(player.id)}
          className="flex h-8 shrink-0 items-center gap-1.5 rounded-full bg-raised-3 pr-3.5 pl-3 text-13 text-fg transition-[background-color,scale] duration-150 ease-out hover:bg-raised-3/70 active:scale-[0.97]"
        >
          <Play size={14} strokeWidth={1.5} fill="currentColor" />
          {player.name}
        </button>
      )}
    </div>
  );
}

function Scrubber({
  media,
  position,
  color,
}: {
  media: Media;
  position: number;
  color: string | null;
}) {
  const pct = media.durationMs ? Math.min(1, position / media.durationMs) : 0;

  const seek = (e: MouseEvent<HTMLDivElement>) => {
    if (!media.canSeek) return;
    const r = e.currentTarget.getBoundingClientRect();
    const ms = ((e.clientX - r.left) / r.width) * media.durationMs;
    const s = useIsland.getState();
    if (s.media) s.set({ media: { ...s.media, positionMs: ms, updatedAtMs: Date.now() } });
    commands.seek(ms);
  };

  return (
    <div className="flex items-center gap-3">
      <span className="w-10 font-mono text-12 text-fg-muted tabular">{clock(position)}</span>
      <div
        data-no-drag
        className={cn("group flex h-4 flex-1 items-center", !media.canSeek && "pointer-events-none")}
        onClick={seek}
      >
        <div className="h-1 w-full overflow-hidden rounded-full bg-raised-3 transition-[scale] duration-150 ease-out group-hover:scale-y-150">
          <div
            className="h-full rounded-full"
            style={{ width: `${pct * 100}%`, background: color ?? "var(--color-fg)" }}
          />
        </div>
      </div>
      <span className="w-10 text-right font-mono text-12 text-fg-muted tabular">
        {clock(media.durationMs)}
      </span>
    </div>
  );
}
