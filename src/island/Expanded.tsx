import { AnimatePresence, motion } from "motion/react";
import { useLayoutEffect, useRef, useState } from "react";
import { timeOfDay } from "../lib/format";
import { useNow } from "../lib/hooks";
import { MediaPanel } from "../modules/NowPlaying";
import { SystemPanel } from "../modules/System";
import { TimerPanel } from "../modules/Timer";
import { availableTabs, useIsland, type Tab } from "../store/island";
import { slide } from "./motion";
import { TabRow } from "./Tabs";

/** The open panel. Reports its height so the island can grow to fit, which
 *  makes the height change between tabs animate instead of snap. */
export function Expanded({ onHeight }: { onHeight: (h: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const media = useIsland((s) => s.media);
  const tab = useIsland((s) => s.tab);
  const set = useIsland((s) => s.set);
  const [dir, setDir] = useState(1);
  const now = useNow(15_000);

  const tabs = availableTabs({ media });
  const current = tabs.includes(tab) ? tab : tabs[0];

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    onHeight(el.offsetHeight);
    const ro = new ResizeObserver(() => onHeight(el.offsetHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, [onHeight]);

  const go = (next: Tab) => {
    if (next === current) return;
    setDir(tabs.indexOf(next) > tabs.indexOf(current) ? 1 : -1);
    set({ tab: next });
  };

  return (
    <div ref={ref} className="flex flex-col gap-3 p-4">
      <div className="flex items-center justify-between">
        <TabRow tabs={tabs} active={current} onChange={go} />
        <span className="pr-1 font-mono text-12 text-fg-muted tabular">
          {timeOfDay(new Date(now))}
        </span>
      </div>
      <div className="relative">
        <AnimatePresence mode="popLayout" custom={dir} initial={false}>
          <motion.div
            key={current}
            custom={dir}
            variants={slide}
            initial="enter"
            animate="center"
            exit="exit"
          >
            {current === "media" ? (
              <MediaPanel />
            ) : current === "timer" ? (
              <TimerPanel />
            ) : (
              <SystemPanel />
            )}
          </motion.div>
        </AnimatePresence>
      </div>
    </div>
  );
}
