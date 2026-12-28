import { AnimatePresence, LayoutGroup, motion } from "motion/react";
import type { PointerEvent as ReactPointerEvent } from "react";
import { useCallback, useEffect, useRef, useState } from "react";
import { commands, inApp } from "../lib/bridge";
import { cn } from "../lib/format";
import { CleaningBubble, CleaningCompact } from "../modules/Cleanup";
import { DictationCard, DictationPill, WordCard, dictationSize } from "../modules/Dictation";
import { DownloadBubble, DownloadCompact } from "../modules/Downloads";
import { EventBubble, EventCompact } from "../modules/EventPill";
import { MEETING_BAR, MEETING_BUBBLE, MeetingBar, MeetingBubble } from "../modules/Meeting";
import { MediaBubble, MediaCompact, MediaWash } from "../modules/NowPlaying";
import { Palette } from "../modules/Palette";
import { TimerCompact, TimerRing } from "../modules/Timer";
import {
  AlertView,
  BrightnessOsd,
  CapsOsd,
  ChargingOsd,
  LaunchOsd,
  PrivacyOsd,
  UnpluggedOsd,
  VolumeOsd,
} from "../modules/Transient";
import {
  availableTabs,
  pickView,
  recording,
  recordingMeeting,
  soonEvent,
  useIsland,
  type Persistent,
  type ViewKind,
} from "../store/island";
import { Expanded } from "./Expanded";
import { GlassFill, useGlass } from "./Glass";
import { GifBackdrop, type Backdrop } from "./GifBackdrop";
import { Idle, idleHasText, idleSize, useBreath, type Tone } from "./Idle";
import { useIdleMedia } from "../lib/idleMedia";
import { bubble, morph, swap } from "./motion";

/** Must match the window width in tauri.conf.json. */
const WIN_W = 480;
const TOP = 8;
const GAP = 8;
const BUBBLE = 36;
const EXPANDED_W = 456;
const CARD_W = 400;

/** PLAN.md section 3. Expanded height follows its content. */
const SIZE: Record<
  Exclude<ViewKind, "expanded" | "palette" | "dictation" | "dictation-card" | "dictation-word">,
  { w: number; h: number; r: number }
> = {
  idle: { w: 120, h: 32, r: 16 },
  meeting: MEETING_BAR,
  media: { w: 160, h: 32, r: 16 },
  event: { w: 280, h: 36, r: 18 },
  timer: { w: 200, h: 36, r: 18 },
  download: { w: 240, h: 36, r: 18 },
  cleaning: { w: 260, h: 36, r: 18 },
  volume: { w: 240, h: 36, r: 18 },
  brightness: { w: 240, h: 36, r: 18 },
  privacy: { w: 288, h: 36, r: 18 },
  charging: { w: 288, h: 36, r: 18 },
  unplugged: { w: 288, h: 36, r: 18 },
  caps: { w: 200, h: 36, r: 18 },
  launch: { w: 240, h: 36, r: 18 },
  alert: { w: 360, h: 72, r: 28 },
};

/** Views whose height follows their content. */
const MEASURED = new Set<ViewKind>(["expanded", "palette", "dictation-card", "dictation-word"]);

/** Views that stay long enough to carry the bar of a recorded call, with Pause
 *  and Stop, on top. The others are gone in a moment. */
const CARRIES_BAR = new Set<ViewKind>([...MEASURED, "alert"]);

/** The day the plan was last shown by itself. */
let planShown = "";

/** Hover must last this long before the island opens, so passing the
 *  cursor across the top of the screen does not open it. */
const OPEN_DELAY = 150;
const CLOSE_DELAY = 250;
/** Opened from the tray: close again if the cursor never comes to it. */
const UNATTENDED_CLOSE = 8000;
/** Press and move this far (px) to start moving the island. */
const DRAG_START = 5;
/** Controls keep their own press behavior; everything else moves the island. */
const NO_DRAG = "button, a, input, textarea, select, [role=button], [role=slider], [role=tab], [data-no-drag]";

function onScrollbar(e: ReactPointerEvent) {
  const t = e.target as HTMLElement;
  if (t.scrollHeight <= t.clientHeight && t.scrollWidth <= t.clientWidth) return false;
  const r = t.getBoundingClientRect();
  return e.clientX >= r.left + t.clientLeft + t.clientWidth || e.clientY >= r.top + t.clientTop + t.clientHeight;
}

// The window is transparent, and WebView2 sometimes leaves old pixels on
// screen where a shrinking panel used to be (thin streaks beside the pill).
// Giving the pill its own layer for two frames makes the compositor redraw
// the area it covered, which clears them without a visible flicker. It runs
// all through the shape change (at most one in flight, so about every third
// frame) and once more when the spring settles, so no streak lasts long
// enough to see.
function repaint(el: HTMLElement | null) {
  if (!el) return;
  if (el.dataset.repaint) {
    el.dataset.again = "1"; // run once more after this one
    return;
  }
  el.dataset.repaint = "1";
  requestAnimationFrame(() => {
    el.style.willChange = "transform";
    requestAnimationFrame(() =>
      requestAnimationFrame(() => {
        el.style.willChange = "";
        delete el.dataset.repaint;
        if (el.dataset.again) {
          delete el.dataset.again;
          repaint(el);
        }
      }),
    );
  });
}

export function Island() {
  const state = useIsland();
  const view = pickView(state);
  const [expandedH, setExpandedH] = useState(176);
  const onHeight = useCallback((h: number) => setExpandedH(Math.ceil(h)), []);
  // Its own height: while one view leaves and the other arrives, both are
  // on the page and would report over each other.
  const [paletteH, setPaletteH] = useState(340);
  const onPaletteHeight = useCallback((h: number) => setPaletteH(Math.ceil(h)), []);
  const [cardH, setCardH] = useState(132);
  const onCardHeight = useCallback((h: number) => setCardH(Math.ceil(h)), []);
  const [wordH, setWordH] = useState(72);
  const onWordHeight = useCallback((h: number) => setWordH(Math.ceil(h)), []);

  const idleMedia = useIdleMedia();
  // A recorded call: its own pill, or a bar on top of what is open. It is one
  // element for both, in the same place, so Pause and Stop stay under the
  // cursor when hovering opens the island.
  const bar = recordingMeeting(state) && (view.kind === "meeting" || CARRIES_BAR.has(view.kind));
  const above = bar && view.kind !== "meeting" ? MEETING_BAR.h : 0;
  const inner =
    view.kind === "expanded"
      ? { w: EXPANDED_W, h: expandedH, r: 28 }
      : view.kind === "palette"
        ? { w: EXPANDED_W, h: paletteH, r: 24 }
      : view.kind === "dictation"
        ? dictationSize(state.dictation)
      : view.kind === "dictation-card"
        ? { w: CARD_W, h: cardH, r: 28 }
      : view.kind === "dictation-word"
        ? { w: CARD_W, h: wordH, r: 28 }
      : view.kind === "idle"
        ? idleSize(
            !!idleMedia,
            state.settings.idleText === "text" && !state.settings.idleCustom.trim()
              ? "none"
              : state.settings.idleText,
            SIZE.idle,
          )
        : SIZE[view.kind];
  const size = { ...inner, h: inner.h + above };

  // Hover intent, from the Rust cursor watch. Only reacts to changes, so it
  // does not close the island on first render. In click mode hovering does
  // not open it, but leaving still closes it. Files dragged over keep it open.
  const hoverSeen = useRef(state.hover);
  const clickMode = state.settings.openOn === "click";
  useEffect(() => {
    if (hoverSeen.current === state.hover) return;
    hoverSeen.current = state.hover;
    if (state.hover && clickMode) return;
    const id = setTimeout(
      () => {
        const s = useIsland.getState();
        if (!state.hover && (s.dragOver || s.picking)) return;
        if (state.hover && (s.moving || press.current)) return;
        s.set({ open: state.hover });
      },
      state.hover ? OPEN_DELAY : CLOSE_DELAY,
    );
    return () => clearTimeout(id);
  }, [state.hover, clickMode]);

  // WebView2 trims its memory a few seconds after the island closes (the
  // closed pill draws little) and works normally again the moment it opens.
  const awake = state.open || state.palette;
  useEffect(() => {
    if (awake) {
      commands.islandMemory(false);
      return;
    }
    const id = setTimeout(() => commands.islandMemory(true), 3000);
    return () => clearTimeout(id);
  }, [awake]);

  // A file dialog opened from the island has closed: if the cursor is not
  // back on the island, close it as leaving would have.
  const pickingSeen = useRef(state.picking);
  useEffect(() => {
    if (pickingSeen.current === state.picking) return;
    pickingSeen.current = state.picking;
    if (state.picking || state.hover) return;
    const id = setTimeout(() => {
      const s = useIsland.getState();
      if (!s.hover && !s.picking && !s.dragOver) s.set({ open: false });
    }, CLOSE_DELAY);
    return () => clearTimeout(id);
  }, [state.picking, state.hover]);

  // Opened without the cursor on it (tray, dropped files): close if it never
  // comes.
  useEffect(() => {
    if (!inApp || !state.open || state.hover || state.dragOver || state.picking) return;
    const id = setTimeout(() => useIsland.getState().set({ open: false }), UNATTENDED_CLOSE);
    return () => clearTimeout(id);
  }, [state.open, state.hover, state.dragOver, state.picking]);

  // Pick the tab when opening: the plan while a meeting is near and the first
  // time on a day with something in it, home while something plays, else the
  // last tab.
  // Closing returns from settings to the tabs.
  useEffect(() => {
    const s = useIsland.getState();
    if (!state.open) {
      if (s.panel !== "tabs" || s.tabAsked) s.set({ panel: "tabs", tabAsked: false });
      return;
    }
    if (s.panel !== "tabs" || s.dragOver || s.tabAsked) return;
    const tabs = availableTabs(s);
    const today = new Date().toDateString();
    const planned = s.calendar.events.length > 0 || s.day.items.some((i) => !i.done);
    if (tabs.includes("today") && (soonEvent(s) || (planned && planShown !== today && !s.media?.playing))) {
      planShown = today;
      s.set({ tab: "today" });
    } else if (s.media?.playing) s.set({ tab: "home" });
    else if (!tabs.includes(s.tab)) s.set({ tab: tabs[0] });
  }, [state.open]);

  // Glass surfaces show the wallpaper under them; keep it lined up while
  // they morph.
  const glass = state.settings.theme === "glass";
  const { ctx: glassCtx, align, Provider: GlassProvider } = useGlass(glass);

  // Tell Rust where the pill is, so only that area takes the mouse.
  const bubbleW = view.bubble === "meeting" ? MEETING_BUBBLE : BUBBLE;
  const total = size.w + (view.bubble ? GAP + bubbleW : 0);
  useEffect(() => {
    commands.setHitRect((WIN_W - total) / 2, TOP, total, size.h);
  }, [total, size.h]);

  // The live dot (PLAN.md section 1): red and pulsing while the microphone
  // or camera is in use, green and pulsing while charging (not sitting
  // plugged in at 100%), red and still when the battery is low.
  const p = state.power;
  const charging = !!p?.hasBattery && p.charging && p.percent < 100;
  const low = !!p?.hasBattery && !p.charging && p.percent <= 20;
  const tone: Tone = recording(state.privacy)
    ? "danger-live"
    : charging
      ? "live"
      : low
        ? "danger"
        : "rest";
  const live = tone === "live" || tone === "danger-live";
  // Still means no idle motion: turned off, battery saver or time away.
  const still = !state.settings.idleAnimation || state.away || !!p?.saver;
  const backdrop: Backdrop =
    view.kind === "idle"
      ? idleHasText(state.settings.idleText, state.settings.idleCustom, tone)
        ? "idle-text"
        : "idle"
      : "hidden";
  const bg = useRef<HTMLDivElement>(null);
  const pill = useRef<HTMLDivElement>(null);
  const clean = () => repaint(pill.current);
  // No breath under a GIF: the picture would stretch and show black at its ends.
  useBreath(bg, view.kind === "idle" && !still && !idleMedia, live);

  // Press on the island (not on a control or scrollbar) and move to drag it
  // somewhere else. A press that does not move stays a click.
  const press = useRef<{ x: number; y: number } | null>(null);
  const dragged = useRef(false);
  useEffect(() => {
    const onMove = (e: PointerEvent) => {
      const p = press.current;
      if (!p) return;
      if ((e.buttons & 1) === 0) {
        press.current = null;
        return;
      }
      if (Math.hypot(e.screenX - p.x, e.screenY - p.y) < DRAG_START) return;
      press.current = null;
      dragged.current = true;
      commands.dragIsland();
    };
    const onUp = () => {
      press.current = null;
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
    window.addEventListener("blur", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      window.removeEventListener("blur", onUp);
    };
  }, []);
  const onPointerDown = (e: ReactPointerEvent) => {
    if (e.button !== 0 || (e.target as Element).closest(NO_DRAG) || onScrollbar(e)) return;
    press.current = { x: e.screenX, y: e.screenY };
    dragged.current = false;
  };

  return (
    <GlassProvider value={glassCtx}>
      <div
        className={cn("flex h-full w-full justify-center", glass && "glass")}
        style={{ paddingTop: TOP }}
      >
        <LayoutGroup>
          <div className="flex items-start" style={{ gap: GAP }}>
            <motion.div
              ref={pill}
              className="relative"
              initial={false}
              animate={{ width: size.w, height: size.h, borderRadius: size.r }}
              transition={morph}
              onUpdate={() => {
                if (glass) align();
                clean();
              }}
              onAnimationComplete={clean}
              onPointerDown={onPointerDown}
              onClick={() => {
                if (dragged.current) {
                  dragged.current = false;
                  return;
                }
                // Dictation stays in view until it is done.
                if (view.kind.startsWith("dictation")) return;
                if (!state.open && !state.palette) useIsland.getState().set({ open: true });
              }}
              style={{ cursor: state.moving ? "grabbing" : undefined }}
            >
              <div ref={bg} className="absolute inset-0 overflow-hidden rounded-[inherit]">
                <GlassFill on={glass} />
                <GifBackdrop mode={backdrop} still={still} />
                <MediaWash on={view.kind === "media"} />
              </div>
              <div className="absolute inset-0 overflow-hidden rounded-[inherit]">
                <AnimatePresence mode="popLayout" initial={false} onExitComplete={clean}>
                  <motion.div
                    key={view.kind}
                    className="absolute inset-0 flex items-start justify-center"
                    variants={swap}
                    initial="out"
                    animate="in"
                    exit="out"
                  >
                    <div
                      className="shrink-0"
                      style={{
                        width: size.w,
                        marginTop: above,
                        height: MEASURED.has(view.kind) ? "auto" : inner.h,
                      }}
                    >
                      <Content
                        kind={view.kind}
                        tone={tone}
                        still={still}
                        onHeight={
                          view.kind === "palette"
                            ? onPaletteHeight
                            : view.kind === "dictation-card"
                              ? onCardHeight
                              : view.kind === "dictation-word"
                                ? onWordHeight
                                : onHeight
                        }
                      />
                    </div>
                  </motion.div>
                </AnimatePresence>
                <AnimatePresence initial={false}>
                  {bar && (
                    <motion.div
                      key="meeting"
                      className="absolute inset-x-0 top-0 flex justify-center"
                      variants={swap}
                      initial="out"
                      animate="in"
                      exit="out"
                    >
                      <MeetingBar />
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </motion.div>

            <AnimatePresence onExitComplete={clean}>
              {view.bubble && (
                <motion.div
                  key={view.bubble === "meeting" ? "meeting" : "bubble"}
                  className="relative grid place-items-center rounded-full"
                  style={{ width: bubbleW, height: BUBBLE }}
                  onUpdate={glass ? align : undefined}
                  variants={bubble}
                  initial="hidden"
                  animate="shown"
                  exit="hidden"
                  transition={morph}
                >
                  <div className="absolute inset-0 overflow-hidden rounded-[inherit]">
                    <GlassFill on={glass} />
                  </div>
                  <div className="relative">
                    <Bubble kind={view.bubble} />
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </div>
        </LayoutGroup>
      </div>
    </GlassProvider>
  );
}

function Bubble({ kind }: { kind: Persistent }) {
  if (kind === "media") return <MediaBubble />;
  if (kind === "download") return <DownloadBubble />;
  if (kind === "cleaning") return <CleaningBubble />;
  if (kind === "meeting") return <MeetingBubble />;
  if (kind === "event") return <EventBubble />;
  return <TimerRing size={20} stroke={2} />;
}

function Content({
  kind,
  tone,
  still,
  onHeight,
}: {
  kind: ViewKind;
  tone: Tone;
  still: boolean;
  onHeight: (h: number) => void;
}) {
  switch (kind) {
    case "idle":
      return <Idle tone={tone} still={still} />;
    case "expanded":
      return <Expanded onHeight={onHeight} />;
    case "palette":
      return <Palette onHeight={onHeight} />;
    case "alert":
      return <AlertView />;
    case "dictation":
      return <DictationPill />;
    case "dictation-card":
      return <DictationCard onHeight={onHeight} />;
    case "dictation-word":
      return <WordCard onHeight={onHeight} />;
    case "volume":
      return <VolumeOsd />;
    case "brightness":
      return <BrightnessOsd />;
    case "privacy":
      return <PrivacyOsd />;
    case "download":
      return <DownloadCompact />;
    case "cleaning":
      return <CleaningCompact />;
    case "charging":
      return <ChargingOsd />;
    case "unplugged":
      return <UnpluggedOsd />;
    case "caps":
      return <CapsOsd />;
    case "launch":
      return <LaunchOsd />;
    case "media":
      return <MediaCompact />;
    case "event":
      return <EventCompact />;
    case "timer":
      return <TimerCompact />;
    case "meeting":
      // The bar is all there is.
      return null;
  }
}
