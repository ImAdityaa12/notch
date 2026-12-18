// Notifications still in the Windows notification center, newest first,
// in the Notification Panel from Liro UI by uvain
// (https://21st.dev/@uvain/components/notification-panel).
//
// Kept from it: the row built around one sentence with a dim line of time
// and place under it, the quoted excerpt, repeats folded into one row with
// a count, an unread dot, a row menu that floats over the panel, archiving
// as a move rather than a delete, and All / Unread / Archived tabs under a
// sliding line. Changed for the island: no heading (the bell tab names the
// panel), mark-all-read sits by the tabs, the picture is the app's icon,
// the sentence is the notification's title, its text is the quote, and the
// panel's settings button clears every notification from Windows.
import { Bell, BellOff, Check, CheckCheck, Inbox, MoreHorizontal, Trash2, X } from "lucide-react";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { commands, loadAppIcons } from "../lib/bridge";
import { ago, cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { Chip, IconButton, icon } from "../island/ui";
import { noticeApps, useIsland, type Notice } from "../store/island";
import { useFittedIcon } from "../lib/iconFit";

const SPRING = { type: "spring", stiffness: 420, damping: 34, mass: 0.8 } as const;
const SOFT = { type: "spring", stiffness: 300, damping: 30 } as const;
/** Height of the scrolling list. */
const LIST_HEIGHT = 292;

type TabId = "all" | "unread" | "archived";
const TABS: { id: TabId; label: string }[] = [
  { id: "all", label: "All" },
  { id: "unread", label: "Unread" },
  { id: "archived", label: "Archived" },
];

/** Repeats from the same app with the same title, folded into one row. */
type Group = { head: Notice; ids: number[]; unread: boolean; archived: boolean };

export function NotificationsPanel() {
  const list = useIsland((s) => s.notifications);
  const access = useIsland((s) => s.notificationAccess);
  const notices = useIsland((s) => s.notices);
  const apps = useIsland((s) => s.apps);
  const now = useNow(30_000);
  const reduced = useReducedMotion();
  const [tab, setTab] = useState<TabId>("all");

  // Opening the tab clears the dot on the bell; rows stay unread until
  // opened or marked.
  useEffect(() => {
    const newest = list[0]?.atMs ?? 0;
    const s = useIsland.getState();
    if (newest > s.notificationsSeenMs) s.set({ notificationsSeenMs: newest });
  }, [list]);

  const appOf = useMemo(() => noticeApps(apps), [apps]);

  const groups = useMemo(() => {
    const isUnread = (n: Notice) =>
      notices.unread.includes(n.id) || (n.atMs > notices.readMs && !notices.read.includes(n.id));
    const map = new Map<string, Group>();
    for (const n of list) {
      const archived = notices.archived.includes(n.id);
      const key = `${archived}|${n.app}|${n.title}`;
      const g = map.get(key);
      if (g) {
        g.ids.push(n.id);
        g.unread ||= isUnread(n);
      } else map.set(key, { head: n, ids: [n.id], unread: isUnread(n), archived });
    }
    return [...map.values()];
  }, [list, notices]);

  const shown = groups.filter((g) =>
    tab === "archived" ? g.archived : tab === "unread" ? g.unread && !g.archived : !g.archived,
  );
  const unreadCount = groups.filter((g) => g.unread && !g.archived).length;

  const setRead = useCallback((ids: number[], read: boolean) => {
    const s = useIsland.getState();
    const n = s.notices;
    s.set({
      notices: {
        ...n,
        read: read ? [...new Set([...n.read, ...ids])] : n.read.filter((x) => !ids.includes(x)),
        unread: read ? n.unread.filter((x) => !ids.includes(x)) : [...new Set([...n.unread, ...ids])],
      },
    });
  }, []);

  const setArchived = useCallback(
    (ids: number[], archived: boolean) => {
      const s = useIsland.getState();
      const n = s.notices;
      s.set({
        notices: {
          ...n,
          archived: archived
            ? [...new Set([...n.archived, ...ids])]
            : n.archived.filter((x) => !ids.includes(x)),
        },
      });
      if (archived) setRead(ids, true);
    },
    [setRead],
  );

  const markAllRead = () => {
    const s = useIsland.getState();
    s.set({
      notices: { ...s.notices, readMs: list[0]?.atMs ?? Date.now(), read: [], unread: [] },
    });
  };

  if (access && access !== "allowed") {
    return (
      <Card>
        <Empty
          icon={<BellOff className="size-[18px]" strokeWidth={1.5} />}
          title="Notification access is off"
          detail="Turn on notification access for Notch in Windows Settings, Privacy & security, Notifications."
        />
      </Card>
    );
  }

  return (
    <Card>
      {/* filters; the island's bell tab already names the panel, so there
          is no heading above them */}
      <div className="flex items-center justify-between">
        <div className="flex items-center gap-1">
          {TABS.map((t) => {
            const count = t.id === "unread" ? unreadCount : 0;
            return (
              <Chip key={t.id} selected={t.id === tab} onClick={() => setTab(t.id)}>
                <span className="inline-flex items-center gap-1.5">
                  {t.label}
                  {count > 0 && (
                    <span className="rounded-full bg-unread px-1.5 text-12 leading-4 font-medium text-white tabular">
                      {count}
                    </span>
                  )}
                </span>
              </Chip>
            );
          })}
        </div>
        <div className="flex items-center gap-0.5">
          <IconButton
            label="Mark all as read"
            className="size-7 disabled:pointer-events-none disabled:opacity-40"
            onClick={markAllRead}
            disabled={unreadCount === 0}
          >
            <CheckCheck {...icon} />
          </IconButton>
          <IconButton
            label="Clear all from Windows"
            className="size-7 disabled:pointer-events-none disabled:opacity-40"
            onClick={commands.notificationsClear}
            disabled={list.length === 0}
          >
            <Trash2 {...icon} />
          </IconButton>
        </div>
      </div>

      {/* list */}
      <div
        data-no-drag
        style={{ height: LIST_HEIGHT }}
        className="-mx-1 flex flex-col gap-1 overflow-y-auto px-1"
      >
        <AnimatePresence initial={false}>
          {shown.map((g) => (
            <motion.div
              key={g.head.id}
              layout={!reduced}
              initial={false}
              exit={
                reduced ? { opacity: 0 } : { opacity: 0, height: 0, transition: { duration: 0.18 } }
              }
              transition={SPRING}
            >
              <Row
                group={g}
                now={now}
                appId={appOf(g.head)?.id}
                onOpen={(appId) => {
                  if (g.unread) setRead(g.ids, true);
                  if (appId) commands.appActivate(appId, false);
                }}
                onRead={() => setRead(g.ids, g.unread)}
                onArchive={() => setArchived(g.ids, !g.archived)}
                onDismiss={() => g.ids.forEach((id) => commands.notificationDismiss(id))}
              />
            </motion.div>
          ))}
        </AnimatePresence>

        {shown.length === 0 && (
          <Empty
            icon={<Bell className="size-[18px]" strokeWidth={1.5} />}
            title={tab === "archived" ? "Nothing archived" : "You are all caught up"}
            detail={
              tab === "archived" ? "Rows you archive land here." : "New notifications show up here."
            }
          />
        )}
      </div>
    </Card>
  );
}

function Card({ children }: { children: React.ReactNode }) {
  return (
    <div
      data-notification-panel=""
      className="flex w-full flex-col gap-2"
    >
      {children}
    </div>
  );
}

function Row({
  group,
  now,
  appId,
  onOpen,
  onRead,
  onArchive,
  onDismiss,
}: {
  group: Group;
  now: number;
  appId?: string;
  onOpen: (appId?: string) => void;
  onRead: () => void;
  onArchive: () => void;
  onDismiss: () => void;
}) {
  const n = group.head;
  const title = n.title || n.app;
  const count = group.ids.length;

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={() => onOpen(appId)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onOpen(appId);
        }
      }}
      className={cn(
        "group/row relative flex w-full cursor-default gap-3 rounded-[14px] bg-raised p-3 text-left transition-colors duration-150 ease-out hover:bg-raised-2 focus-visible:ring-2 focus-visible:ring-fg/25 focus-visible:outline-none",
      )}
    >
      <span className="grid size-8 shrink-0 place-items-center">
        <NoticeIcon src={n.icon} appId={appId} name={n.app} />
      </span>

      <div className="min-w-0 flex-1">
        <div className="flex items-start gap-2">
          <div className="min-w-0 flex-1">
            <p className="m-0 break-words whitespace-pre-line text-13 leading-[1.45] font-medium text-fg">
              {title}
            </p>

            {/* time, place, and how many times it happened */}
            <div className="mt-0.5 flex flex-wrap items-center gap-x-1.5 gap-y-1 text-12 text-fg-muted">
              <span className="tabular">{ago(n.atMs, now)}</span>
              <span aria-hidden className="opacity-50">
                ·
              </span>
              <span className="truncate">{n.app}</span>
              {count > 1 && (
                <span className="ml-0.5 rounded-full bg-raised-3 px-1.5 text-12 leading-4 text-fg-2">
                  {count} updates
                </span>
              )}
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1.5 pt-0.5">
            <RowMenu
              unread={group.unread}
              archived={group.archived}
              onRead={onRead}
              onArchive={onArchive}
              onDismiss={onDismiss}
            />
            {group.unread ? (
              <span aria-label="Unread" className="size-[7px] shrink-0 rounded-full bg-unread" />
            ) : (
              <span className="size-[7px] shrink-0" />
            )}
          </div>
        </div>

        {n.body && (
          <p className="m-0 mt-2 break-words whitespace-pre-line rounded-[10px] bg-raised-2 px-2.5 py-1.5 text-12 leading-[1.5] text-fg-2 group-hover/row:bg-raised-3">
            {n.body}
          </p>
        )}
      </div>
    </div>
  );
}

const MENU_W = 184;
const MENU_GAP = 6;

/**
 * The row menu. It renders in a portal so the scrolling list cannot cut it
 * off, is placed against the window by hand, and flips above its button
 * when the panel has no room below.
 */
function RowMenu({
  unread,
  archived,
  onRead,
  onArchive,
  onDismiss,
}: {
  unread: boolean;
  archived: boolean;
  onRead: () => void;
  onArchive: () => void;
  onDismiss: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [box, setBox] = useState({ top: 0, left: 0, above: false });
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);

  /** The scrolling list the button lives in, to tell when it leaves. */
  const scroller = useCallback(() => {
    let el = triggerRef.current?.parentElement ?? null;
    while (el) {
      const o = getComputedStyle(el).overflowY;
      if ((o === "auto" || o === "scroll") && el.scrollHeight > el.clientHeight) return el;
      el = el.parentElement;
    }
    return null;
  }, []);

  const place = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return setOpen(false);
    const r = trigger.getBoundingClientRect();
    const listBox = scroller()?.getBoundingClientRect();
    if (listBox && (r.bottom < listBox.top + 4 || r.top > listBox.bottom - 4)) return setOpen(false);

    const height = menuRef.current?.offsetHeight ?? 108;
    // Stay over the panel: its bounds decide the flip, the window clamps.
    const panel = trigger.closest("[data-notification-panel]")?.getBoundingClientRect();
    const lowest = Math.min(panel?.bottom ?? window.innerHeight, window.innerHeight - 8);
    const highest = Math.max(panel?.top ?? 0, 8);
    const fitsBelow = r.bottom + MENU_GAP + height <= lowest;
    const fitsAbove = r.top - MENU_GAP - height >= highest;
    const above = !fitsBelow && fitsAbove;
    let top = above ? r.top - MENU_GAP - height : r.bottom + MENU_GAP;
    if (!fitsBelow && !fitsAbove) top = Math.max(highest, lowest - height);
    top = Math.min(Math.max(top, 8), Math.max(8, window.innerHeight - height - 8));
    setBox({
      top,
      left: Math.max(8, Math.min(r.right - MENU_W, window.innerWidth - MENU_W - 8)),
      above,
    });
  }, [scroller]);

  useLayoutEffect(() => {
    if (open) place();
  }, [open, place]);

  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!menuRef.current?.contains(t) && !triggerRef.current?.contains(t)) setOpen(false);
    };
    const key = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    const move = () => place();
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", key);
    window.addEventListener("scroll", move, true);
    window.addEventListener("resize", move);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", key);
      window.removeEventListener("scroll", move, true);
      window.removeEventListener("resize", move);
    };
  }, [open, place]);

  // The island closing takes the panel away: take the menu with it.
  useEffect(() => () => setOpen(false), []);

  const item =
    "flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-13 text-fg-2 transition-colors hover:bg-fg/[0.08] hover:text-fg";
  const choose = (fn: () => void) => (e: React.MouseEvent) => {
    e.stopPropagation();
    fn();
    setOpen(false);
  };

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-label="Row options"
        aria-expanded={open}
        aria-haspopup="menu"
        onClick={(e) => {
          e.stopPropagation();
          setOpen((o) => !o);
        }}
        className={cn(
          "grid size-6 place-items-center rounded-[7px] transition-colors hover:bg-raised-3 hover:text-fg focus-visible:opacity-100",
          open
            ? "bg-raised-3 text-fg"
            : "text-fg-muted opacity-70 group-hover/row:opacity-100",
        )}
      >
        <MoreHorizontal className="size-4" />
      </button>

      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={menuRef}
              role="menu"
              data-no-drag
              onPointerDown={(e) => e.stopPropagation()}
              initial={{ opacity: 0, scale: 0.98, y: box.above ? 4 : -4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.98, y: box.above ? 4 : -4 }}
              transition={SOFT}
              style={{ position: "fixed", top: box.top, left: box.left, width: MENU_W }}
              className={cn(
                "z-[70] rounded-xl border border-hairline bg-raised-2 p-1 font-sans shadow-[0_16px_36px_-14px_rgb(0_0_0/0.6)]",
                box.above ? "origin-bottom-right" : "origin-top-right",
              )}
            >
              <button type="button" role="menuitem" className={item} onClick={choose(onRead)}>
                <Check className="size-3.5 text-fg-muted" />
                {unread ? "Mark as read" : "Mark as unread"}
              </button>
              <button type="button" role="menuitem" className={item} onClick={choose(onArchive)}>
                <Inbox className="size-3.5 text-fg-muted" />
                {archived ? "Move to inbox" : "Archive"}
              </button>
              <button type="button" role="menuitem" className={item} onClick={choose(onDismiss)}>
                <X className="size-3.5 text-fg-muted" />
                Remove from Windows
              </button>
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}

function Empty({ icon, title, detail }: { icon: React.ReactNode; title: string; detail: string }) {
  return (
    <div className="flex flex-col items-center gap-2 px-6 py-10 text-center">
      <span className="grid size-10 place-items-center rounded-xl bg-raised text-fg-muted">
        {icon}
      </span>
      <p className="m-0 text-13 font-medium text-fg">{title}</p>
      <p className="m-0 max-w-[280px] text-12 text-fg-muted">{detail}</p>
    </div>
  );
}

/** Every app's icon at one size: full tiles fill the frame, glyphs are
 *  trimmed of their empty margin and centred on a soft tile. */
function NoticeIcon({ src, appId, name }: { src?: string | null; appId?: string; name: string }) {
  const cached = useIsland((s) => (appId ? s.appIcons[appId] : undefined));
  useEffect(() => {
    if (!src && appId) loadAppIcons([appId]);
  }, [src, appId]);
  const fitted = useFittedIcon(src ?? cached);

  if (fitted?.tile) {
    return (
      <img
        src={fitted.url}
        alt=""
        draggable={false}
        className="size-8 shrink-0 rounded-[9px] object-cover"
      />
    );
  }
  return (
    <span className="grid size-8 shrink-0 place-items-center rounded-[9px] bg-raised-2 group-hover/row:bg-raised-3">
      {fitted ? (
        <img src={fitted.url} alt="" draggable={false} className="size-5 object-contain" />
      ) : (
        <span className="text-13 font-medium text-fg-2">{name.trim().charAt(0).toUpperCase() || "?"}</span>
      )}
    </span>
  );
}
