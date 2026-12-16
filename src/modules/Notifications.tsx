// Notifications still in the Windows notification center, newest first.
// Click one to open its app; the cross removes it from Windows too.
import { BellOff, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo } from "react";
import { commands } from "../lib/bridge";
import { ago } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type Notice } from "../store/island";
import { AppIcon } from "./Apps";

export function NotificationsPanel() {
  const list = useIsland((s) => s.notifications);
  const access = useIsland((s) => s.notificationAccess);
  const apps = useIsland((s) => s.apps);
  const now = useNow(30_000);

  // Opening the tab marks everything as seen.
  useEffect(() => {
    const newest = list[0]?.atMs ?? 0;
    const s = useIsland.getState();
    if (newest > s.notificationsSeenMs) s.set({ notificationsSeenMs: newest });
  }, [list]);

  const byName = useMemo(() => new Map(apps.map((a) => [a.name.toLowerCase(), a])), [apps]);

  if (access && access !== "allowed") {
    return (
      <Empty
        title="Notification access is off"
        detail="Turn on notification access for Notch in Windows Settings, Privacy & security, Notifications."
      />
    );
  }
  if (list.length === 0) return <Empty title="You're all caught up" detail="New notifications show up here." />;

  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between">
        <span className="text-12 text-fg-muted">
          {list.length} {list.length === 1 ? "notification" : "notifications"}
        </span>
        <button
          type="button"
          onClick={commands.notificationsClear}
          className="h-6 rounded-lg px-2 text-12 text-fg-2 transition-colors duration-150 ease-out hover:bg-raised-2 hover:text-fg"
        >
          Clear all
        </button>
      </div>
      <div className="-mx-1 flex max-h-[232px] flex-col gap-1 overflow-y-auto px-1"
        data-no-drag>
        <AnimatePresence initial={false}>
          {list.map((n) => (
            <Row key={n.id} n={n} now={now} appId={byName.get(n.app.toLowerCase())?.id} />
          ))}
        </AnimatePresence>
      </div>
    </div>
  );
}

function Row({ n, now, appId }: { n: Notice; now: number; appId?: string }) {
  const title = n.title || n.app;
  return (
    <motion.div
      layout
      initial={{ opacity: 0, y: -6 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, x: 24, transition: { duration: 0.15 } }}
      transition={{ type: "spring", stiffness: 500, damping: 40 }}
      className="group relative flex shrink-0 gap-3 rounded-[14px] bg-raised p-3 shadow-[inset_0_0_0_1px_var(--color-hairline)] transition-colors duration-150 ease-out hover:bg-raised-2"
      role={appId ? "button" : undefined}
      tabIndex={appId ? 0 : undefined}
      onClick={() => appId && commands.appLaunch(appId)}
      onKeyDown={(e) => e.key === "Enter" && appId && commands.appLaunch(appId)}
    >
      <span className="pt-0.5">
        <AppIcon id={n.icon ? undefined : appId} name={n.app} size={28} src={n.icon} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2 text-12 text-fg-muted">
          <span className="truncate">{n.app}</span>
          <span className="shrink-0 tabular">{ago(n.atMs, now)}</span>
        </span>
        <span className="block truncate text-13 font-medium text-fg">{title}</span>
        {n.body && <span className="line-clamp-2 text-12 text-fg-2">{n.body}</span>}
      </span>
      <button
        type="button"
        aria-label="Dismiss"
        title="Dismiss"
        onClick={(e) => {
          e.stopPropagation();
          commands.notificationDismiss(n.id);
        }}
        className="absolute top-2 right-2 grid size-6 place-items-center rounded-lg text-fg-muted opacity-0 transition-[opacity,background-color,color] duration-150 ease-out group-hover:opacity-100 hover:bg-raised-3 hover:text-fg focus-visible:opacity-100"
      >
        <X size={14} strokeWidth={1.5} />
      </button>
    </motion.div>
  );
}

function Empty({ title, detail }: { title: string; detail: string }) {
  return (
    <div className="flex flex-col items-center gap-2 py-6 text-center">
      <span className="grid size-10 place-items-center rounded-xl bg-raised text-fg-muted">
        <BellOff size={18} strokeWidth={1.5} />
      </span>
      <span className="text-14 font-medium text-fg">{title}</span>
      <span className="max-w-[280px] text-12 text-fg-muted">{detail}</span>
    </div>
  );
}
