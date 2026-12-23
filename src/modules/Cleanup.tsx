// Storage cleanup (PLAN.md section 13h): every cache and build folder on
// this PC with its size and a switch, project folders under their own
// heading, system files behind one admin prompt, and fast-growing folders
// reported but never deleted. Listing the sizes is the dry run; a clean
// waits out the undo pill, then shows the flux bar while it runs.
import {
  BrushCleaning,
  Clock,
  Code,
  Container,
  FolderGit2,
  FolderOpen,
  Gamepad2,
  Globe,
  HardDrive,
  Package,
  RotateCw,
  ShieldCheck,
  Square,
  Trash2,
  TrendingUp,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { FluxBar } from "../island/FluxBar";
import { glide } from "../island/motion";
import { Button, Chip, IconButton, Toggle, icon } from "../island/ui";
import { UndoPill } from "../island/UndoPill";
import { commands, UNDO_MS } from "../lib/bridge";
import { bytes, cn } from "../lib/format";
import {
  choiceOf,
  cleanable,
  useIsland,
  type Choice,
  type Growth,
  type Settings,
  type StorageItem,
} from "../store/island";

const GROUP_ICON: Record<StorageItem["group"], typeof Package> = {
  dev: Package,
  docker: Container,
  temp: Clock,
  gpu: Gamepad2,
  browser: Globe,
  editor: Code,
  system: HardDrive,
  project: FolderGit2,
};

const CHOICES: Choice[] = ["always", "ask", "never"];
const CHOICE_LABEL: Record<Choice, string> = { always: "Auto", ask: "Ask", never: "Never" };
const CHOICE_HINT: Record<Choice, string> = {
  always: "Cleaned without asking, also by the weekly clean",
  ask: "Cleaned only when you pick it",
  never: "Only its size is shown",
};

/** Projects untouched this long are picked by default (section 13e). */
const STALE_DAYS = 30;

/** Selected unless the person flipped its switch. */
function pickedByDefault(settings: Settings, i: StorageItem) {
  if (!cleanable(settings, i)) return false;
  if (i.group === "project") return (i.ageDays ?? 0) >= STALE_DAYS;
  return choiceOf(settings, i) === "always";
}

export function CleanupPanel() {
  const storage = useIsland((s) => s.storage);
  const settings = useIsland((s) => s.settings);
  const cleaning = useIsland((s) => s.cleaning);
  const pending = useIsland((s) => s.cleanPending);
  const result = useIsland((s) => s.cleanResult);
  const [flipped, setFlipped] = useState<Record<string, boolean>>({});
  const [hovered, setHovered] = useState<string | null>(null);

  useEffect(() => commands.storageRefresh(), []);
  // An app closed while the list is open: its cache becomes cleanable
  // without measuring everything again.
  useEffect(() => {
    const id = setInterval(() => {
      if (!useIsland.getState().cleaning?.active) commands.storageRecheck();
    }, 3000);
    return () => clearInterval(id);
  }, []);
  /** Clean one item, through the same undo pill. */
  const cleanOne = (i: StorageItem) =>
    commands.cleanRequest([i.id], i.size ?? 0, `Freeing ${bytes(i.size ?? 0)} · ${i.name}`);

  const items = useMemo(
    () => (storage?.items ?? []).filter((i) => i.size === null || i.size > 0 || (i.kept ?? 0) > 0),
    [storage],
  );
  const caches = items.filter((i) => i.group !== "project" && !i.admin);
  const projects = items.filter((i) => i.group === "project");
  const system = items.filter((i) => i.admin);
  const growth = storage?.growth ?? [];

  const picked = (i: StorageItem) => cleanable(settings, i) && (flipped[i.id] ?? pickedByDefault(settings, i));
  const all = items.filter((i) => cleanable(settings, i));
  const chosen = all.filter(picked);
  const sum = (list: StorageItem[]) => list.reduce((n, i) => n + (i.size ?? 0), 0);
  const systemReady = system.filter((i) => !i.manual && !i.blocked && (i.size ?? 0) > 0);

  const busy = !!cleaning?.active || !!pending;
  const ask = (list: StorageItem[], system = false) => {
    const total = sum(list);
    commands.cleanRequest(
      list.map((i) => i.id),
      total,
      system ? "Cleaning system files" : `Freeing ${bytes(total)}`,
      system,
    );
  };

  const firstScan = !storage || (storage.scanning && items.length === 0);

  return (
    <div className="flex flex-col gap-2">
      <DiskLine />

      {firstScan ? (
        <div className="flex h-24 flex-col items-center justify-center rounded-xl bg-raised px-6 shadow-[inset_0_0_0_1px_var(--color-hairline)]">
          <FluxBar label="Looking for caches" ariaLabel="Measuring" />
        </div>
      ) : items.length === 0 && growth.length === 0 ? (
        <div className="flex h-24 flex-col items-center justify-center gap-1 rounded-xl bg-raised shadow-[inset_0_0_0_1px_var(--color-hairline)]">
          <BrushCleaning {...icon} className="text-fg-2" />
          <span className="text-13 text-fg">Nothing to clean</span>
          <span className="text-12 text-fg-muted">No caches or build folders found on this PC</span>
        </div>
      ) : (
        <div
          className="-mx-1 flex max-h-[236px] flex-col overflow-y-auto px-1"
          data-no-drag
          onMouseLeave={() => setHovered(null)}
        >
          <Section title="Caches" total={sum(caches)}>
            {caches.map((i) => (
              <ItemRow
                key={i.id}
                item={i}
                settings={settings}
                picked={picked(i)}
                hovered={hovered === i.id}
                onHover={() => setHovered(i.id)}
                disabled={busy}
                onPick={(on) => setFlipped((f) => ({ ...f, [i.id]: on }))}
                onClean={() => cleanOne(i)}
              />
            ))}
          </Section>
          {(projects.length > 0 || storage?.scanning) && (
            <Section title="Projects" total={sum(projects)} busy={storage?.scanning && projects.length === 0}>
              {projects.map((i) => (
                <ItemRow
                  key={i.id}
                  item={i}
                  settings={settings}
                  picked={picked(i)}
                  hovered={hovered === i.id}
                  onHover={() => setHovered(i.id)}
                  disabled={busy}
                  onPick={(on) => setFlipped((f) => ({ ...f, [i.id]: on }))}
                  onClean={() => cleanOne(i)}
                />
              ))}
            </Section>
          )}
          {system.length > 0 && (
            <Section title="System files" total={sum(system.filter((i) => !i.manual))}>
              {system.map((i) => (
                <ItemRow
                  key={i.id}
                  item={i}
                  settings={settings}
                  picked={false}
                  hovered={hovered === i.id}
                  onHover={() => setHovered(i.id)}
                  disabled={busy}
                  onPick={() => {}}
                  action={
                    i.manual ? (
                      <Chip
                        selected={false}
                        disabled={busy}
                        onClick={() => commands.cleanRequest([i.id], 0, "Compacting Docker disk", true)}
                      >
                        Compact
                      </Chip>
                    ) : null
                  }
                />
              ))}
              {systemReady.length > 0 && (
                <div className="flex h-10 shrink-0 items-center justify-between pl-2">
                  <span className="text-12 text-fg-muted">One admin prompt for all of them</span>
                  <Button disabled={busy} onClick={() => ask(systemReady, true)} className="flex items-center gap-2 px-3">
                    <ShieldCheck size={14} strokeWidth={1.5} />
                    Clean system files
                  </Button>
                </div>
              )}
            </Section>
          )}
          {growth.length > 0 && (
            <Section title="Growing fast">
              {growth.map((g) => (
                <GrowthRow key={g.path} g={g} hovered={hovered === g.path} onHover={() => setHovered(g.path)} />
              ))}
            </Section>
          )}
        </div>
      )}

      <div className="relative flex h-14 shrink-0 items-center">
        <AnimatePresence mode="popLayout" initial={false}>
          {cleaning?.active ? (
            <motion.div key="progress" className="flex w-full items-end gap-3" {...fade}>
              <FluxBar
                className="min-w-0 flex-1"
                value={cleaning.total > 0 ? (cleaning.freed / cleaning.total) * 100 : (cleaning.done / Math.max(1, cleaning.count)) * 100}
                label={cleaning.label ? cleaning.label : "Starting"}
              />
              <span className="mb-[-3px] shrink-0 font-mono text-12 whitespace-nowrap text-fg-2 tabular">
                {bytes(cleaning.freed)}
                {cleaning.total > 0 && <span className="text-fg-muted"> / {bytes(cleaning.total)}</span>}
              </span>
              <IconButton label="Stop cleaning" className="-mb-2 size-7" onClick={commands.storageStop}>
                <Square size={14} strokeWidth={1.5} />
              </IconButton>
            </motion.div>
          ) : pending ? (
            <motion.div key="undo" className="flex w-full justify-center" {...fade}>
              <UndoPill
                open
                label={pending.label}
                durationMs={UNDO_MS}
                endsAt={pending.endsAt}
                remainingMs={pending.remainingMs}
                onUndo={commands.cleanUndo}
                onHold={commands.cleanHold}
              />
            </motion.div>
          ) : (
            <motion.div key="actions" className="flex w-full items-center justify-between gap-2" {...fade}>
              <span className="min-w-0 truncate text-12 text-fg-muted">
                {result ? <ResultLine result={result} /> : chosen.length ? `${bytes(sum(chosen))} selected` : "Pick items to clean"}
              </span>
              <span className="flex shrink-0 gap-2">
                <Button disabled={chosen.length === 0 || firstScan} onClick={() => ask(chosen)}>
                  Clean
                </Button>
                <Button variant="primary" disabled={all.length === 0 || firstScan} onClick={() => ask(all)}>
                  Free all{all.length > 0 && <span className="font-mono tabular"> · {bytes(sum(all))}</span>}
                </Button>
              </span>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}

const fade = {
  initial: { opacity: 0, y: 6 },
  animate: { opacity: 1, y: 0, transition: { duration: 0.2, ease: [0.22, 1, 0.36, 1] } },
  exit: { opacity: 0, y: -4, transition: { duration: 0.12 } },
} as const;

/** "Freed 12.4 GB · Chrome cache: Chrome was open". */
function ResultLine({ result }: { result: NonNullable<ReturnType<typeof useIsland.getState>["cleanResult"]> }) {
  const first = result.skipped[0];
  return (
    <span title={result.skipped.map((s) => `${s.name}: ${s.reason}`).join("\n")}>
      <span className="text-fg">
        {result.cancelled ? "Stopped" : "Freed"} {bytes(result.freed)}
      </span>
      {first && (
        <>
          {" · "}
          {first.name}: {first.reason.toLowerCase()}
          {result.skipped.length > 1 && ` and ${result.skipped.length - 1} more`}
        </>
      )}
    </span>
  );
}

/** "C: · 41.2 GB free of 476 GB", with a refresh button. */
function DiskLine() {
  const storage = useIsland((s) => s.storage);
  const scanning = !!storage?.scanning;
  const used = storage && storage.total > 0 ? 1 - storage.free / storage.total : 0;
  const low = storage && storage.total > 0 && storage.free / storage.total < 0.1;
  return (
    <div className="flex h-8 items-center gap-3">
      <span className="grid size-8 place-items-center text-fg-2">
        <HardDrive {...icon} className={low ? "text-danger" : undefined} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-13 text-fg">
          {storage && storage.total > 0 ? (
            <>
              <span className="font-mono tabular">{bytes(storage.free)}</span> free
              <span className="text-fg-muted"> of {bytes(storage.total)}</span>
            </>
          ) : (
            "Storage"
          )}
        </span>
        <span className="mt-1 block h-1 overflow-hidden rounded-full bg-raised-3">
          <span
            className={cn("block h-full rounded-full", low ? "bg-danger" : "bg-fg-2")}
            style={{ width: `${Math.round(used * 100)}%` }}
          />
        </span>
      </span>
      <IconButton
        label={scanning ? "Measuring" : "Measure again"}
        className="size-7"
        disabled={scanning}
        onClick={commands.storageScan}
      >
        <RotateCw {...icon} className={scanning ? "opacity-60" : undefined} />
      </IconButton>
    </div>
  );
}

function Section({
  title,
  total,
  busy,
  children,
}: {
  title: string;
  total?: number;
  busy?: boolean;
  children: ReactNode;
}) {
  return (
    <div className="flex shrink-0 flex-col">
      <div className="mt-1 flex h-7 shrink-0 items-center justify-between px-2">
        <span className="text-12 text-fg-muted">{title}</span>
        {busy ? (
          <span className="text-12 text-fg-muted">Measuring</span>
        ) : (
          total !== undefined && total > 0 && <span className="font-mono text-12 text-fg-muted tabular">{bytes(total)}</span>
        )}
      </div>
      {children}
    </div>
  );
}

function detailOf(i: StorageItem) {
  if (i.blocked) return i.blocked;
  if (i.warn) return i.warn;
  if (i.kept) return `Keeps ${bytes(i.kept)} still in use${i.size ? "" : ", nothing more to free"}`;
  if (i.group === "project") {
    const age = i.ageDays === null ? "" : i.ageDays < 1 ? "Changed today" : `Untouched ${i.ageDays} d`;
    return [age, i.note].filter(Boolean).join(" · ");
  }
  if (i.note) return i.note;
  if (i.count > 1) return `${i.count} folders`;
  return i.path ?? "";
}

function ItemRow({
  item,
  settings,
  picked,
  hovered,
  disabled,
  onHover,
  onPick,
  onClean,
  action,
}: {
  item: StorageItem;
  settings: Settings;
  picked: boolean;
  hovered: boolean;
  disabled: boolean;
  onHover: () => void;
  onPick: (on: boolean) => void;
  /** Clean just this item now. */
  onClean?: () => void;
  action?: ReactNode;
}) {
  const Glyph = GROUP_ICON[item.group];
  const choice = choiceOf(settings, item);
  const never = choice === "never";
  const canPick = cleanable(settings, item);
  const showChoice = item.group !== "project" && !item.admin;
  const next = CHOICES[(CHOICES.indexOf(choice) + 1) % CHOICES.length];

  return (
    <div
      className="group relative flex h-11 shrink-0 items-center gap-3 rounded-[10px] px-2"
      onMouseEnter={onHover}
      title={item.path ?? undefined}
    >
      {hovered && (
        <motion.span layoutId="cleanup-hover" transition={glide} className="absolute inset-0 rounded-[10px] bg-raised" />
      )}
      <span className="relative grid size-7 shrink-0 place-items-center rounded-lg bg-raised-2 text-fg-2">
        <Glyph size={14} strokeWidth={1.5} />
      </span>
      <span className="relative min-w-0 flex-1">
        <span className={cn("block truncate text-13", never ? "text-fg-2" : "text-fg")}>{item.name}</span>
        <span className={cn("block truncate text-12", item.warn && !item.blocked ? "text-fg-2" : "text-fg-muted")}>
          {detailOf(item)}
        </span>
      </span>
      <span className={cn("relative shrink-0 font-mono text-12 tabular", never ? "text-fg-muted" : "text-fg-2")}>
        {item.size === null ? "–" : bytes(item.size)}
      </span>
      {onClean && (
        <IconButton
          label={canPick ? `Clean ${item.name} now` : `${item.name} cannot be cleaned now`}
          disabled={!canPick || disabled}
          onClick={onClean}
          className={cn(
            "relative size-7 shrink-0 opacity-0 group-hover:opacity-100 focus-visible:opacity-100",
            (!canPick || disabled) && "group-hover:opacity-40",
          )}
        >
          <Trash2 size={14} strokeWidth={1.5} />
        </IconButton>
      )}
      {showChoice && (
        <button
          type="button"
          title={`${CHOICE_LABEL[choice]}: ${CHOICE_HINT[choice]}. Click for ${CHOICE_LABEL[next]}`}
          aria-label={`${item.name}: ${CHOICE_LABEL[choice]}. Change to ${CHOICE_LABEL[next]}`}
          onClick={() => commands.setCleanupChoice(item.id, next)}
          className="relative h-6 w-12 shrink-0 rounded-md text-12 text-fg-2 transition-[background-color,color,scale] duration-150 ease-out hover:bg-raised-3 hover:text-fg active:scale-[0.97]"
        >
          {CHOICE_LABEL[choice]}
        </button>
      )}
      {action ? (
        <span className="relative shrink-0">{action}</span>
      ) : item.admin ? null : (
        <span className={cn("relative shrink-0", (!canPick || disabled) && "pointer-events-none opacity-40")}>
          <Toggle label={`Clean ${item.name}`} checked={picked} onChange={onPick} />
        </span>
      )}
    </div>
  );
}

function GrowthRow({ g, hovered, onHover }: { g: Growth; hovered: boolean; onHover: () => void }) {
  const name = g.path.split("\\").filter(Boolean).pop() ?? g.path;
  return (
    <div className="relative flex h-11 shrink-0 items-center gap-3 rounded-[10px] px-2" onMouseEnter={onHover} title={g.path}>
      {hovered && (
        <motion.span layoutId="cleanup-hover" transition={glide} className="absolute inset-0 rounded-[10px] bg-raised" />
      )}
      <span className="relative grid size-7 shrink-0 place-items-center rounded-lg bg-raised-2 text-danger">
        <TrendingUp size={14} strokeWidth={1.5} />
      </span>
      <span className="relative min-w-0 flex-1">
        <span className="block truncate text-13 text-fg">{name}</span>
        <span className="block truncate text-12 text-fg-muted">
          +{bytes(g.grew)} in {g.days} d · {g.path}
        </span>
      </span>
      <span className="relative shrink-0 font-mono text-12 text-fg-2 tabular">{bytes(g.size)}</span>
      <IconButton label="Show in Explorer" className="relative size-7" onClick={() => commands.revealPath(g.path)}>
        <FolderOpen size={14} strokeWidth={1.5} />
      </IconButton>
    </div>
  );
}

/* ---------- In the System tab, and in the pill while cleaning ---------- */

/** "Clean up 23.4 GB": opens the list. */
export function CleanupRow() {
  const storage = useIsland((s) => s.storage);
  const settings = useIsland((s) => s.settings);
  const cleaning = useIsland((s) => s.cleaning);
  const set = useIsland((s) => s.set);
  useEffect(() => commands.storageRefresh(10 * 60_000), []);

  const total = (storage?.items ?? []).filter((i) => cleanable(settings, i)).reduce((n, i) => n + (i.size ?? 0), 0);
  const label = cleaning?.active
    ? `Cleaning · ${bytes(cleaning.freed)} freed`
    : !storage || (storage.scanning && total === 0)
      ? "Measuring storage"
      : total > 0
        ? `Clean up ${bytes(total)}`
        : "Storage";
  const low = storage && storage.total > 0 && storage.free / storage.total < 0.1;

  return (
    <button
      type="button"
      onClick={() => set({ panel: "cleanup" })}
      className="flex h-8 items-center gap-3 rounded-[10px] pr-2 text-left transition-[background-color,scale] duration-150 ease-out hover:bg-raised active:scale-[0.99]"
    >
      <span className={cn("grid size-8 place-items-center", low ? "text-danger" : "text-fg-2")}>
        <BrushCleaning {...icon} />
      </span>
      <span className="min-w-0 flex-1 truncate text-13 text-fg">{label}</span>
      {storage && storage.total > 0 && (
        <span className="font-mono text-12 text-fg-muted tabular">{bytes(storage.free)} free</span>
      )}
    </button>
  );
}

/** The pill while a clean runs: the amount freed so far and a small bar. */
export function CleaningCompact() {
  const cleaning = useIsland((s) => s.cleaning);
  const value = cleaning && cleaning.total > 0 ? (cleaning.freed / cleaning.total) * 100 : undefined;
  return (
    <div className="flex h-full items-center gap-3 px-3">
      <BrushCleaning {...icon} className="shrink-0 text-live" />
      <span className="shrink-0 font-mono text-13 text-fg tabular">{bytes(cleaning?.freed ?? 0)}</span>
      <FluxBar className="min-w-0 flex-1" barClassName="h-1.5" showLabel={false} value={value} />
    </div>
  );
}

export function CleaningBubble() {
  return <BrushCleaning size={14} strokeWidth={1.5} className="text-live" />;
}
