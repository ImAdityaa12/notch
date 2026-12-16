import { AnimatePresence, LayoutGroup, motion } from "motion/react";
import { useCallback, useEffect, useRef, useState } from "react";
import { commands } from "../lib/bridge";
import { MediaCompact } from "../modules/NowPlaying";
import { TimerCompact, TimerRing } from "../modules/Timer";
import { AlertView, CapsOsd, ChargingOsd, UnpluggedOsd, VolumeOsd } from "../modules/Transient";
import { availableTabs, pickView, useIsland, type ViewKind } from "../store/island";
import { Expanded } from "./Expanded";
import { Idle, useBreath } from "./Idle";
import { bubble, morph, swap } from "./motion";

/** Must match the window width in tauri.conf.json. */
const WIN_W = 480;
const TOP = 8;
const GAP = 8;
const BUBBLE = 36;
const EXPANDED_W = 400;

/** PLAN.md section 3. Expanded height follows its content. */
const SIZE: Record<Exclude<ViewKind, "expanded">, { w: number; h: number; r: number }> = {
  idle: { w: 96, h: 32, r: 16 },
  media: { w: 288, h: 36, r: 18 },
  timer: { w: 200, h: 36, r: 18 },
  volume: { w: 240, h: 36, r: 18 },
  charging: { w: 288, h: 36, r: 18 },
  unplugged: { w: 288, h: 36, r: 18 },
  caps: { w: 200, h: 36, r: 18 },
  alert: { w: 360, h: 72, r: 28 },
};

/** Hover must last this long before the island opens, so passing the
 *  cursor across the top of the screen does not open it. */
const OPEN_DELAY = 150;
const CLOSE_DELAY = 250;

export function Island() {
  const state = useIsland();
  const view = pickView(state);
  const [expandedH, setExpandedH] = useState(176);
  const onHeight = useCallback((h: number) => setExpandedH(Math.ceil(h)), []);

  const size =
    view.kind === "expanded" ? { w: EXPANDED_W, h: expandedH, r: 28 } : SIZE[view.kind];

  // Hover intent, from the Rust cursor watch. Only reacts to changes, so it
  // does not close the island on first render.
  const hoverSeen = useRef(state.hover);
  useEffect(() => {
    if (hoverSeen.current === state.hover) return;
    hoverSeen.current = state.hover;
    const id = setTimeout(
      () => useIsland.getState().set({ open: state.hover }),
      state.hover ? OPEN_DELAY : CLOSE_DELAY,
    );
    return () => clearTimeout(id);
  }, [state.hover]);

  // Pick the tab when opening: what is playing first, else the last tab.
  useEffect(() => {
    if (!state.open) return;
    const s = useIsland.getState();
    const tabs = availableTabs(s);
    if (s.media?.playing) s.set({ tab: "media" });
    else if (!tabs.includes(s.tab)) s.set({ tab: tabs[0] });
  }, [state.open]);

  // Tell Rust where the pill is, so only that area takes the mouse.
  const total = size.w + (view.bubble ? GAP + BUBBLE : 0);
  useEffect(() => {
    commands.setHitRect((WIN_W - total) / 2, TOP, total, size.h);
  }, [total, size.h]);

  // Live means something is happening: charging, not sitting plugged in at
  // 100%. Still means pause the idle motion: battery saver or time away.
  const live =
    !!state.power?.hasBattery && state.power.charging && state.power.percent < 100;
  const still = state.away || !!state.power?.saver;
  const bg = useRef<HTMLDivElement>(null);
  useBreath(bg, view.kind === "idle" && !still, live);

  return (
    <div className="flex h-full w-full justify-center" style={{ paddingTop: TOP }}>
      <LayoutGroup>
        <div className="flex items-start" style={{ gap: GAP }}>
          <motion.div
            className="relative"
            initial={false}
            animate={{ width: size.w, height: size.h, borderRadius: size.r }}
            transition={morph}
            onClick={() => !state.open && useIsland.getState().set({ open: true })}
          >
            <div
              ref={bg}
              className="absolute inset-0 rounded-[inherit] bg-island shadow-[inset_0_0_0_1px_var(--color-hairline)]"
            />
            <div className="absolute inset-0 overflow-hidden rounded-[inherit]">
              <AnimatePresence mode="popLayout" initial={false}>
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
                      height: view.kind === "expanded" ? "auto" : size.h,
                    }}
                  >
                    <Content kind={view.kind} live={live} still={still} onHeight={onHeight} />
                  </div>
                </motion.div>
              </AnimatePresence>
            </div>
          </motion.div>

          <AnimatePresence>
            {view.bubble && (
              <motion.div
                key="bubble"
                className="grid place-items-center rounded-full bg-island shadow-[inset_0_0_0_1px_var(--color-hairline)]"
                style={{ width: BUBBLE, height: BUBBLE }}
                variants={bubble}
                initial="hidden"
                animate="shown"
                exit="hidden"
                transition={morph}
              >
                <TimerRing size={20} stroke={2} />
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </LayoutGroup>
    </div>
  );
}

function Content({
  kind,
  live,
  still,
  onHeight,
}: {
  kind: ViewKind;
  live: boolean;
  still: boolean;
  onHeight: (h: number) => void;
}) {
  switch (kind) {
    case "idle":
      return <Idle live={live} still={still} />;
    case "expanded":
      return <Expanded onHeight={onHeight} />;
    case "alert":
      return <AlertView />;
    case "volume":
      return <VolumeOsd />;
    case "charging":
      return <ChargingOsd />;
    case "unplugged":
      return <UnpluggedOsd />;
    case "caps":
      return <CapsOsd />;
    case "media":
      return <MediaCompact />;
    case "timer":
      return <TimerCompact />;
  }
}
