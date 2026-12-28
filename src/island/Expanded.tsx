import { ChevronLeft, Palette, Search, Settings } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useLayoutEffect, useRef, useState, type ComponentType } from "react";
import { timeOfDay } from "../lib/format";
import { useNow } from "../lib/hooks";
import { CleanupPanel } from "../modules/Cleanup";
import { ClipboardPanel } from "../modules/Clipboard";
import { DictationPanel } from "../modules/DictationSettings";
import { DictationTab } from "../modules/DictationTab";
import { HomePanel } from "../modules/Home";
import { MailAccounts } from "../modules/mail/Accounts";
import { InboxPanel } from "../modules/mail/Inbox";
import { NotificationsPanel } from "../modules/Notifications";
import { StatsPanel } from "../modules/Stats";
import { SettingsPanel } from "../modules/Settings";
import { ShelfPanel } from "../modules/Shelf";
import { SystemPanel } from "../modules/System";
import { TodayPanel } from "../modules/Today";
import { commands } from "../lib/bridge";
import { availableTabs, THEMES, useIsland, type Tab } from "../store/island";
import { slide } from "./motion";
import { TabRow } from "./Tabs";
import { IconButton, icon } from "./ui";

const PANELS: Record<Tab, ComponentType> = {
  home: HomePanel,
  today: TodayPanel,
  notifications: NotificationsPanel,
  stats: StatsPanel,
  mail: InboxPanel,
  shelf: ShelfPanel,
  clipboard: ClipboardPanel,
  dictation: DictationTab,
  system: SystemPanel,
};

const PANEL_TITLE = { settings: "Settings", cleanup: "Storage", mail: "Mail accounts", dictation: "Dictation" };

/** The open panel. Reports its height so the island can grow to fit, which
 *  makes the height change between tabs animate instead of snap. */
export function Expanded({ onHeight }: { onHeight: (h: number) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const settings = useIsland((s) => s.settings);
  const tab = useIsland((s) => s.tab);
  const panel = useIsland((s) => s.panel);
  const set = useIsland((s) => s.set);
  const [dir, setDir] = useState(1);
  const now = useNow(15_000);

  const tabs = availableTabs({ settings });
  const current = tabs.includes(tab) ? tab : tabs[0];
  // Settings sits to the right of every tab; cleanup opens from System.
  const key = panel === "tabs" ? current : panel;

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

  const toggleSettings = () => {
    const opening = panel === "tabs";
    setDir(opening ? 1 : -1);
    set({ panel: opening ? "settings" : "tabs" });
  };

  const back = () => {
    if (panel !== "dictation") return toggleSettings();
    // It opened from settings.
    setDir(-1);
    set({ panel: "settings" });
  };

  const Panel = PANELS[current];

  return (
    <div ref={ref} className="flex flex-col gap-3 p-4">
      <div className="flex h-10 items-center justify-between">
        {panel !== "tabs" ? (
          <div className="flex items-center gap-1">
            <IconButton label="Back" className="size-7" onClick={back}>
              <ChevronLeft {...icon} />
            </IconButton>
            <span className="text-13 text-fg">{PANEL_TITLE[panel]}</span>
          </div>
        ) : (
          <TabRow tabs={tabs} active={current} onChange={go} />
        )}
        <div className="flex items-center gap-1">
          {/* With every tab on, there is no room for the time. */}
          {(panel !== "tabs" || tabs.length < 8) && (
            <span className="pr-1 font-mono text-12 whitespace-nowrap text-fg-muted tabular">
              {timeOfDay(new Date(now))}
            </span>
          )}
          {panel === "tabs" && <SearchButton />}
          {panel === "tabs" && <ThemeButton />}
          {panel === "tabs" && (
            <IconButton label="Settings" className="size-7" onClick={toggleSettings}>
              <Settings {...icon} />
            </IconButton>
          )}
        </div>
      </div>
      <div className="relative">
        <AnimatePresence mode="popLayout" custom={dir} initial={false}>
          <motion.div
            key={key}
            custom={dir}
            variants={slide}
            initial="enter"
            animate="center"
            exit="exit"
          >
            {panel === "settings" ? (
              <SettingsPanel />
            ) : panel === "cleanup" ? (
              <CleanupPanel />
            ) : panel === "mail" ? (
              <MailAccounts />
            ) : panel === "dictation" ? (
              <DictationPanel />
            ) : (
              <Panel />
            )}
          </motion.div>
        </AnimatePresence>
      </div>
    </div>
  );
}

/** App search, for when the shortcut is off or forgotten. */
function SearchButton() {
  const hotkey = useIsland((s) => s.settings.paletteHotkey);
  return (
    <IconButton
      label={hotkey ? `Search apps (${hotkey})` : "Search apps"}
      className="size-7"
      onClick={() => commands.paletteOpen()}
    >
      <Search {...icon} />
    </IconButton>
  );
}

/** One click to the next theme, for switching with the mood. */
function ThemeButton() {
  const theme = useIsland((s) => s.settings.theme);
  const i = THEMES.findIndex((t) => t.id === theme);
  const next = THEMES[(i + 1) % THEMES.length];
  return (
    <IconButton
      label={`Theme: ${THEMES[i]?.label ?? theme}. Switch to ${next.label}`}
      className="size-7"
      onClick={() => commands.setSettings({ theme: next.id })}
    >
      <Palette {...icon} />
    </IconButton>
  );
}
