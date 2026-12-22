// The Now Playing card, built from the Dither Music Player parts (see
// parts.tsx). Its audio engine is replaced by an adapter over the Windows
// media session: position and duration come from SMTC, play/pause/skip/seek
// go to Rust, and the equalizer moves with Notch's live output level.
import "@fontsource/instrument-serif";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { commands, onPeak } from "../../lib/bridge";
import { useIsland, type Media } from "../../store/island";
import {
  BAND_COUNT,
  DitherBackground,
  PlayPauseMorph,
  ProgressDots,
  RollingTime,
  SkipDotButton,
  Squircle,
  TitleText,
  formatTime,
  syntheticSpectrum,
  useRafLoop,
} from "./parts";

const COLOR = "#ffffff";
const CONTROLS_SCALE = 0.8;

/** What the parts read from an audio engine, backed by the media session. */
function useMediaEngine(media: Media) {
  const ref = useRef(media);
  ref.current = media;
  const level = useRef(0);
  const clock = useRef(0);
  const raw = useRef(new Float32Array(BAND_COUNT));
  const smoothed = useRef(new Float32Array(BAND_COUNT));
  const bass = useRef(0);

  // Real output level, fast attack and slow release.
  useEffect(
    () =>
      onPeak((p) => {
        level.current = Math.max(p, level.current * 0.85);
      }),
    [],
  );

  return useMemo(
    () => ({
      getCurrentTime: () => {
        const m = ref.current;
        const ms = m.playing
          ? Math.min(m.durationMs, m.positionMs + Math.max(0, Date.now() - m.updatedAtMs))
          : m.positionMs;
        return ms / 1000;
      },
      getBufferedRatio: () => 1,
      // A moving spectrum shape scaled by the real level: Windows does not
      // give other apps' frequency data, only how loud the output is.
      sampleSpectrum: (dt: number) => {
        const playing = ref.current.playing;
        clock.current += dt;
        syntheticSpectrum(clock.current, raw.current);
        const gain = playing ? Math.min(1, Math.sqrt(level.current) * 1.35) : 0;
        const out = smoothed.current;
        for (let i = 0; i < BAND_COUNT; i += 1) {
          const target = raw.current[i] * gain;
          const tau = target > out[i] ? 0.035 : 0.18;
          out[i] += (target - out[i]) * Math.min(1, dt / tau);
        }
        const target = (out[0] * 0.6 + out[1] * 0.4) * (playing ? 1 : 0);
        const tau = target > bass.current ? 0.06 : 0.3;
        bass.current += (target - bass.current) * Math.min(1, dt / tau);
        return { bands: out, bass: bass.current };
      },
      getBass: () => bass.current,
    }),
    [],
  );
}

export function Player({ media }: { media: Media }) {
  const reducedMotion = useReducedMotion() ?? false;
  const cardRef = useRef<HTMLDivElement | null>(null);
  const thumbRef = useRef<HTMLDivElement | null>(null);
  const playRef = useRef<HTMLButtonElement | null>(null);
  const raf = useRafLoop(cardRef);
  const engine = useMediaEngine(media);

  const [hovered, setHovered] = useState(false);
  const [shockwave, setShockwave] = useState(0);
  const [display, setDisplay] = useState(0);
  const [scrub, setScrub] = useState<number | null>(null);
  const [centers, setCenters] = useState({ thumb: { x: 48, y: 48 }, play: { x: 212, y: 170 } });

  const duration = media.durationMs / 1000;
  const trackKey = `${media.app}-${media.title}-${media.artist}`;

  // Where the art and play button sit, for the background's dissolve and
  // shockwave origins.
  useEffect(() => {
    const card = cardRef.current?.getBoundingClientRect();
    const t = thumbRef.current?.getBoundingClientRect();
    const p = playRef.current?.getBoundingClientRect();
    if (!card || !t || !p) return;
    setCenters({
      thumb: { x: t.left - card.left + t.width / 2, y: t.top - card.top + t.height / 2 },
      play: { x: p.left - card.left + p.width / 2, y: p.top - card.top + p.height / 2 },
    });
  }, [trackKey]);

  // The art breathes with the bass.
  useEffect(
    () =>
      raf.subscribe("thumb-breath", () => {
        const node = thumbRef.current;
        if (!node) return false;
        if (!media.playing || reducedMotion) {
          node.style.transform = "scale(1)";
          return false;
        }
        node.style.transform = `scale(${(1 + engine.getBass() * 0.02).toFixed(4)})`;
        return true;
      }),
    [engine, media.playing, raf, reducedMotion],
  );

  const toggle = () => {
    setShockwave((k) => k + 1);
    // Show the change at once; the next media event confirms it.
    const s = useIsland.getState();
    if (s.media) s.set({ media: { ...s.media, playing: !s.media.playing } });
    commands.media("toggle");
  };

  const seek = (seconds: number) => {
    if (!media.canSeek) return;
    const ms = seconds * 1000;
    const s = useIsland.getState();
    if (s.media) s.set({ media: { ...s.media, positionMs: ms, updatedAtMs: Date.now() } });
    commands.seek(ms);
  };

  const shown = scrub ?? display;
  const artistWords = (media.artist || media.album || media.app).split(" ");

  return (
    <div
      ref={cardRef}
      className="relative text-white select-none"
      onPointerEnter={() => setHovered(true)}
      onPointerLeave={() => setHovered(false)}
      style={
        {
          "--mp-font-title": "'Instrument Serif', Georgia, serif",
          "--mp-font-body": "var(--font-sans)",
        } as React.CSSProperties
      }
    >
      <Squircle
        radius={26}
        strokeColor="rgba(255, 255, 255, 0.08)"
        topHighlightColor="rgba(255, 255, 255, 0.14)"
        className="w-full overflow-hidden"
        style={{ backgroundColor: "rgba(8, 8, 10, 0.82)", padding: 16 }}
      >
        <div aria-hidden className="pointer-events-none absolute inset-0">
          {media.art && (
            <DitherBackground
              artworkSrc={media.art}
              color={COLOR}
              grain={2.5}
              isPlaying={media.playing}
              isHovered={hovered}
              reducedMotion={reducedMotion}
              shockwaveKey={shockwave}
              getBass={engine.getBass}
              thumbCenter={centers.thumb}
              playCenter={centers.play}
              raf={raf}
            />
          )}
        </div>

        <div className="relative z-10 flex flex-col">
          <div className="flex items-center gap-3.5">
            <div ref={thumbRef} className="size-16 shrink-0">
              <Squircle radius={18} strokeColor="rgba(255, 255, 255, 0.1)" className="size-full overflow-hidden bg-white/5">
                <AnimatePresence mode="sync" initial={false}>
                  {media.art ? (
                    <motion.img
                      key={media.art.slice(-48)}
                      src={media.art}
                      alt=""
                      draggable={false}
                      initial={{ opacity: 0, scale: reducedMotion ? 1 : 1.04 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0 }}
                      transition={{ duration: 0.4, ease: [0.23, 1, 0.32, 1] }}
                      className="absolute inset-0 size-full object-cover"
                    />
                  ) : (
                    <div className="absolute inset-0 grid place-items-center bg-white/[0.06] text-white/35">
                      <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6">
                        <path d="M9 18V5l12-2v13" />
                        <circle cx="6" cy="18" r="3" />
                        <circle cx="18" cy="16" r="3" />
                      </svg>
                    </div>
                  )}
                </AnimatePresence>
              </Squircle>
            </div>

            <div className="min-w-0 flex-1">
              <AnimatePresence mode="wait" initial={false}>
                <motion.div key={trackKey}>
                  <TitleText text={media.title || "Unknown title"} trackKey={trackKey} reducedMotion={reducedMotion} />
                  <div className="mt-1 truncate text-13 font-medium text-white/55">
                    {artistWords.map((word, i) => (
                      <motion.span
                        key={`${trackKey}-a-${i}`}
                        initial={reducedMotion ? { opacity: 0 } : { opacity: 0, y: 8, filter: "blur(6px)" }}
                        animate={reducedMotion ? { opacity: 1 } : { opacity: 1, y: 0, filter: "blur(0px)", transitionEnd: { filter: "none" } }}
                        transition={{ duration: 0.42, delay: 0.06 + i * 0.03, ease: [0.23, 1, 0.32, 1] }}
                        className="inline-block"
                      >
                        {word}
                        {i < artistWords.length - 1 ? " " : ""}
                      </motion.span>
                    ))}
                  </div>
                  <div className="mt-0.5 flex items-center gap-1.5 text-12 text-white/40">
                    {media.playing && <span className="size-1.5 rounded-full bg-live" />}
                    <span className="truncate">{media.app || "Media"}</span>
                  </div>
                </motion.div>
              </AnimatePresence>
            </div>
          </div>

          <div className="mt-3" data-no-drag>
            <ProgressDots
              color={COLOR}
              duration={duration}
              isPlaying={media.playing}
              isEnded={false}
              reducedMotion={reducedMotion}
              getCurrentTime={engine.getCurrentTime}
              getBufferedRatio={engine.getBufferedRatio}
              sampleSpectrum={engine.sampleSpectrum}
              onSeek={seek}
              onScrubStateChange={(on, t) => setScrub(on ? t : null)}
              onDisplayTimeTick={setDisplay}
              raf={raf}
            />
          </div>

          <div
            className="mt-1 grid h-[52px] items-center"
            style={{ gridTemplateColumns: "minmax(34px, 1fr) auto minmax(34px, 1fr)" }}
          >
            <div className="justify-self-start text-12 font-medium text-white/70 tabular">
              <RollingTime seconds={shown} instant={scrub !== null} reducedMotion={reducedMotion} />
            </div>
            <div
              className="flex items-center justify-center gap-1"
              style={{ transform: `scale(${CONTROLS_SCALE})`, margin: `0 ${-((1 - CONTROLS_SCALE) * 88).toFixed(0)}px` }}
            >
              <SkipDotButton
                direction="prev"
                disabled={!media.canPrev}
                reducedMotion={reducedMotion}
                onClick={() => commands.media("prev")}
                raf={raf}
              />
              <PlayPauseMorph
                buttonRef={playRef}
                isPlaying={media.playing}
                isBuffering={false}
                isError={false}
                color={COLOR}
                reducedMotion={reducedMotion}
                onClick={toggle}
                raf={raf}
              />
              <SkipDotButton
                direction="next"
                disabled={!media.canNext}
                reducedMotion={reducedMotion}
                onClick={() => commands.media("next")}
                raf={raf}
              />
            </div>
            <div className="justify-self-end text-12 font-medium text-white/70 tabular">
              {duration > 0 ? formatTime(duration) : ""}
            </div>
          </div>
        </div>
      </Squircle>
    </div>
  );
}
