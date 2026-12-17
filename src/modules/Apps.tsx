// Quick apps on the home panel: pinned Start menu apps, one click to launch.
// The pencil opens a picker over the whole All apps list.
import { Check, Pencil, Plus } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import { Dock, DockDivider, DockItem } from "../island/Dock";
import { icon } from "../island/ui";
import { commands, loadAppIcons, watchRunning } from "../lib/bridge";
import { cn } from "../lib/format";
import { noticeApps, useIsland, type AppEntry } from "../store/island";

const MAX_PINNED = 8;

/** Pinned first by default, when the user has not picked yet: common apps
 *  that are installed. */
const DEFAULTS = [
  "Google Chrome",
  "Microsoft Edge",
  "Firefox",
  "Spotify",
  "File Explorer",
  "Visual Studio Code",
  "WhatsApp",
  "Slack",
  "Discord",
  "Terminal",
  "Settings",
  "Calculator",
  "Notepad",
];

export function usePinned(): AppEntry[] {
  const apps = useIsland((s) => s.apps);
  const pinned = useIsland((s) => s.settings.pinnedApps);
  return useMemo(() => {
    if (pinned) return pinned.map((id) => apps.find((a) => a.id === id)).filter((a): a is AppEntry => !!a);
    const byName = new Map(apps.map((a) => [a.name.toLowerCase(), a]));
    return DEFAULTS.map((n) => byName.get(n.toLowerCase()))
      .filter((a): a is AppEntry => !!a)
      .slice(0, 7);
  }, [apps, pinned]);
}

/** An app's icon, or its first letter while the icon loads or if it has none. */
export function AppIcon({
  id,
  name,
  size,
  src,
  noFetch,
}: {
  id?: string;
  name: string;
  size: number;
  src?: string | null;
  /** The caller loads the icon itself (executable paths, not app ids). */
  noFetch?: boolean;
}) {
  const cached = useIsland((s) => (id ? s.appIcons[id] : undefined));
  useEffect(() => {
    if (id && !src && !noFetch) loadAppIcons([id]);
  }, [id, src, noFetch]);
  const img = src ?? cached;
  if (img) {
    return (
      <img
        src={img}
        alt=""
        draggable={false}
        className="shrink-0 object-contain"
        style={{ width: size, height: size }}
      />
    );
  }
  return (
    <span
      className="grid shrink-0 place-items-center rounded-[8px] bg-raised-3 font-medium text-fg-2"
      style={{ width: size, height: size, fontSize: Math.round(size * 0.45) }}
    >
      {name.trim().charAt(0).toUpperCase() || "?"}
    </span>
  );
}

/** Pinned apps in a magnifying dock; the pencil at the end edits them. */
export function QuickApps({ onEdit }: { onEdit: () => void }) {
  const pinned = usePinned();
  const apps = useIsland((s) => s.apps);
  const loaded = apps.length > 0;
  const running = useIsland((s) => s.running);
  const notifying = useNotifyingApps(apps);

  useEffect(() => loadAppIcons(pinned.map((a) => a.id)), [pinned]);
  const ids = pinned.map((a) => a.id).join("|");
  useEffect(() => watchRunning(ids ? ids.split("|") : []), [ids]);

  return (
    <Dock>
      {pinned.map((a) => (
        <DockItem
          key={a.id}
          label={a.name}
          onClick={() => commands.appActivate(a.id)}
          running={running.includes(a.id)}
          badge={notifying.has(a.id)}
        >
          <DockIcon id={a.id} name={a.name} />
        </DockItem>
      ))}
      <DockDivider />
      <DockItem label={pinned.length ? "Edit apps" : "Add apps"} onClick={onEdit} disabled={!loaded}>
        <span className="grid size-full place-items-center rounded-[12px] bg-raised-2 text-fg-2">
          {pinned.length ? <Pencil size={16} strokeWidth={1.5} /> : <Plus {...icon} />}
        </span>
      </DockItem>
    </Dock>
  );
}

/** Ids of apps with a notification still in the notification center that
 *  the user has not archived in the panel. */
function useNotifyingApps(apps: AppEntry[]) {
  const notifications = useIsland((s) => s.notifications);
  const archived = useIsland((s) => s.notices.archived);
  return useMemo(() => {
    const appOf = noticeApps(apps);
    const out = new Set<string>();
    for (const n of notifications) {
      const app = !archived.includes(n.id) && appOf(n);
      if (app) out.add(app.id);
    }
    return out;
  }, [apps, notifications, archived]);
}

/** An app icon that fills its dock item as the item grows. */
function DockIcon({ id, name }: { id: string; name: string }) {
  const src = useIsland((s) => s.appIcons[id]);
  if (src) return <img src={src} alt="" draggable={false} className="size-full object-contain" />;
  return (
    <span className="grid size-full place-items-center rounded-[12px] bg-raised-3 text-14 font-medium text-fg-2">
      {name.trim().charAt(0).toUpperCase()}
    </span>
  );
}

/** Every app, A to Z, with the pinned ones checked. Click to pin or unpin. */
export function AppPicker({ onDone }: { onDone: () => void }) {
  const apps = useIsland((s) => s.apps);
  const pinned = usePinned();
  const [ids, setIds] = useState(() => pinned.map((a) => a.id));
  const [letter, setLetter] = useState<string | null>(null);

  const letters = useMemo(() => {
    const set = new Set(apps.map((a) => initial(a.name)));
    return [...set].sort();
  }, [apps]);
  const shown = letter ? apps.filter((a) => initial(a.name) === letter) : apps;

  useEffect(() => loadAppIcons(shown.slice(0, 60).map((a) => a.id)), [shown]);

  const toggle = (id: string) => {
    const next = ids.includes(id) ? ids.filter((x) => x !== id) : ids.length < MAX_PINNED ? [...ids, id] : ids;
    setIds(next);
    commands.setSettings({ pinnedApps: next });
  };

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between">
        <span className="text-12 text-fg-muted">
          {ids.length} of {MAX_PINNED} pinned
        </span>
        <button
          type="button"
          onClick={onDone}
          className="h-6 rounded-lg bg-fg px-2.5 text-12 font-medium text-island transition-[background-color,scale] duration-150 ease-out hover:bg-white active:scale-[0.97]"
        >
          Done
        </button>
      </div>
      <div className="flex flex-wrap gap-0.5">
        <LetterChip active={letter === null} onClick={() => setLetter(null)}>
          All
        </LetterChip>
        {letters.map((l) => (
          <LetterChip key={l} active={letter === l} onClick={() => setLetter(l)}>
            {l}
          </LetterChip>
        ))}
      </div>
      <div className="-mx-1 grid max-h-[176px] grid-cols-2 gap-0.5 overflow-y-auto px-1"
        data-no-drag>
        <AnimatePresence initial={false}>
          {shown.map((a) => {
            const on = ids.includes(a.id);
            return (
              <motion.button
                key={a.id}
                type="button"
                layout="position"
                onClick={() => toggle(a.id)}
                aria-pressed={on}
                className={cn(
                  "flex h-9 min-w-0 items-center gap-2 rounded-[10px] px-2 text-left text-13 transition-colors duration-150 ease-out",
                  on ? "bg-raised-2 text-fg" : "text-fg-2 hover:bg-raised hover:text-fg",
                )}
              >
                <AppIcon id={a.id} name={a.name} size={20} />
                <span className="min-w-0 flex-1 truncate">{a.name}</span>
                {on && <Check size={14} strokeWidth={2} className="shrink-0 text-fg" />}
              </motion.button>
            );
          })}
        </AnimatePresence>
      </div>
    </div>
  );
}

function initial(name: string) {
  const c = name.trim().charAt(0).toUpperCase();
  return /[A-Z]/.test(c) ? c : "#";
}

function LetterChip({ active, onClick, children }: { active: boolean; onClick: () => void; children: string }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={cn(
        "h-5 min-w-5 rounded-md px-1 font-mono text-12 leading-5 transition-colors duration-150 ease-out",
        active ? "bg-fg text-island" : "text-fg-muted hover:bg-raised-2 hover:text-fg",
      )}
    >
      {children}
    </button>
  );
}
