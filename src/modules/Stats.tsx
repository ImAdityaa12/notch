// PC stats: CPU, GPU, memory and disk at a glance, then GPUs and network,
// then the apps using the most. Rust collects only while this tab is open.
import { ArrowDown, ArrowUp } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Chip } from "../island/ui";
import { loadExeIcons, watchStats } from "../lib/bridge";
import { bytes, cn } from "../lib/format";
import { useIsland, type Proc, type Stats } from "../store/island";
import { AppIcon } from "./Apps";

type Sort = "cpu" | "ram" | "gpu";

const HISTORY = 40;

export function StatsPanel() {
  const stats = useIsland((s) => s.stats);
  const [sort, setSort] = useState<Sort>("cpu");
  const history = useHistory(stats);

  useEffect(() => watchStats(), []);

  if (!stats) {
    return <div className="grid h-[320px] place-items-center text-13 text-fg-muted">Reading your PC…</div>;
  }

  const gpu = busiestGpu(stats);
  const disk = stats.disks.find((d) => d.name === "C:") ?? stats.disks[0];

  return (
    <div className="flex flex-col gap-3">
      <div className="grid grid-cols-4 gap-2">
        <Gauge
          label="CPU"
          value={stats.cpu}
          history={history.cpu}
          detail={[temp(stats.cpuTemp), stats.cpuMhz ? `${(stats.cpuMhz / 1000).toFixed(1)} GHz` : null]
            .filter(Boolean)
            .join(" · ")}
          hot={(stats.cpuTemp ?? 0) >= 90}
        />
        <Gauge
          label="GPU"
          value={gpu?.usage ?? 0}
          history={history.gpu}
          detail={[temp(gpu?.temp ?? null), gpu ? shortGpu(gpu.name) : null].filter(Boolean).join(" · ")}
          hot={(gpu?.temp ?? 0) >= 87}
        />
        <Gauge
          label="Memory"
          value={(stats.ramUsed / stats.ramTotal) * 100}
          detail={`${gb(stats.ramUsed)} / ${gb(stats.ramTotal)} GB`}
        />
        <Gauge
          label="Disk"
          value={stats.diskActive}
          detail={disk ? `${disk.name} ${Math.round((disk.used / disk.total) * 100)}% full` : ""}
        />
      </div>

      <div className="grid grid-cols-[minmax(0,1fr)_88px] gap-2">
        <div className="flex min-w-0 flex-col justify-center gap-1 rounded-[14px] bg-raised px-3 py-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]">
          {stats.gpus.map((g) => (
            <div key={g.name} className="flex items-center gap-2 text-12">
              <span className="min-w-0 flex-1 truncate text-fg-2">{g.name}</span>
              <Bar value={g.usage} />
              <span className="w-8 shrink-0 text-right text-fg tabular">{Math.round(g.usage)}%</span>
              <span className={cn("w-7 shrink-0 text-right tabular", (g.temp ?? 0) >= 87 ? "text-danger" : "text-fg-muted")}>
                {g.temp !== null ? `${Math.round(g.temp)}°` : "—"}
              </span>
              <span className="w-[52px] shrink-0 text-right text-fg-muted tabular">
                {g.memTotal > 0 ? `${gb(g.memUsed)}/${gb(g.memTotal)}G` : bytes(g.memUsed)}
              </span>
            </div>
          ))}
        </div>
        <div className="flex flex-col justify-center gap-1 rounded-[14px] bg-raised px-2.5 py-2 text-12 whitespace-nowrap shadow-[inset_0_0_0_1px_var(--color-hairline)]">
          <span className="flex items-center gap-1.5 text-fg">
            <ArrowDown size={12} strokeWidth={2} className="text-fg-muted" />
            <span className="tabular">{rate(stats.netDown)}</span>
          </span>
          <span className="flex items-center gap-1.5 text-fg">
            <ArrowUp size={12} strokeWidth={2} className="text-fg-muted" />
            <span className="tabular">{rate(stats.netUp)}</span>
          </span>
        </div>
      </div>

      <TopApps list={stats.top} sort={sort} onSort={setSort} />
    </div>
  );
}

/* ---------- Gauges ---------- */

function Gauge({
  label,
  value,
  detail,
  history,
  hot,
}: {
  label: string;
  value: number;
  detail: string;
  history?: number[];
  hot?: boolean;
}) {
  const v = Math.max(0, Math.min(100, value));
  const r = 22;
  const c = 2 * Math.PI * r;
  const high = v >= 90;
  return (
    <div className="relative flex flex-col items-center gap-1 overflow-hidden rounded-[16px] bg-raised px-1 pt-2.5 pb-2 shadow-[inset_0_0_0_1px_var(--color-hairline)]">
      {history && history.length > 1 && <Spark values={history} />}
      <div className="relative size-12">
        <svg viewBox="0 0 56 56" className="size-full -rotate-90">
          <circle cx="28" cy="28" r={r} fill="none" stroke="var(--color-raised-3)" strokeWidth="4" />
          <circle
            cx="28"
            cy="28"
            r={r}
            fill="none"
            stroke={high ? "var(--color-danger)" : "var(--color-fg)"}
            strokeWidth="4"
            strokeLinecap="round"
            strokeDasharray={c}
            strokeDashoffset={c * (1 - v / 100)}
            className="transition-[stroke-dashoffset] duration-700 ease-out"
          />
        </svg>
        <span className="absolute inset-0 grid place-items-center text-14 font-medium text-fg tabular">
          {Math.round(v)}
          <span className="sr-only">%</span>
        </span>
      </div>
      <span className="relative text-12 leading-4 text-fg-2">{label}</span>
      <span
        className={cn("relative w-full truncate px-1 text-center text-12 tabular", hot ? "text-danger" : "text-fg-muted")}
        title={detail}
      >
        {detail || "\u00a0"}
      </span>
    </div>
  );
}

/** Recent values as a faint area behind a gauge. */
function Spark({ values }: { values: number[] }) {
  const w = 100;
  const h = 40;
  const step = w / (HISTORY - 1);
  const start = HISTORY - values.length;
  const pts = values.map((v, i) => `${((start + i) * step).toFixed(1)},${(h - (Math.min(100, v) / 100) * h).toFixed(1)}`);
  const area = `M${(start * step).toFixed(1)},${h} L${pts.join(" L")} L${w},${h} Z`;
  return (
    <svg
      viewBox={`0 0 ${w} ${h}`}
      preserveAspectRatio="none"
      aria-hidden
      className="pointer-events-none absolute inset-x-0 bottom-0 h-1/2 w-full opacity-60"
    >
      <path d={area} fill="rgb(238 240 245 / 0.06)" />
    </svg>
  );
}

function Bar({ value }: { value: number }) {
  return (
    <span className="h-1 w-14 shrink-0 overflow-hidden rounded-full bg-raised-3">
      <span
        className="block h-full rounded-full bg-fg transition-[width] duration-700 ease-out"
        style={{ width: `${Math.max(0, Math.min(100, value))}%` }}
      />
    </span>
  );
}

/* ---------- Top apps ---------- */

const SORTS: [Sort, string][] = [
  ["cpu", "CPU"],
  ["ram", "Memory"],
  ["gpu", "GPU"],
];

function TopApps({ list, sort, onSort }: { list: Proc[]; sort: Sort; onSort: (s: Sort) => void }) {
  const sorted = [...list].sort((a, b) => b[sort] - a[sort]).slice(0, 5);

  useEffect(() => {
    loadExeIcons(sorted.map((p) => p.path).filter((p): p is string => !!p));
  }, [sorted.map((p) => p.path).join("|")]);

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between">
        <span className="text-12 text-fg-muted">Top apps</span>
        <div className="flex gap-0.5">
          {SORTS.map(([key, label]) => (
            <Chip key={key} selected={sort === key} className="h-6 px-2 text-12" onClick={() => onSort(key)}>
              {label}
            </Chip>
          ))}
        </div>
      </div>
      <div className="flex flex-col">
        {sorted.map((p) => (
          <div key={p.name} className="flex h-7 items-center gap-2.5 rounded-[10px] px-1.5 text-13 hover:bg-raised">
            <AppIcon key={p.path ?? p.name} id={p.path ?? undefined} name={p.name} size={18} noFetch />
            <span className="min-w-0 flex-1 truncate text-fg">
              {p.name}
              {p.count > 1 && <span className="pl-1.5 text-12 text-fg-muted tabular">{p.count}</span>}
            </span>
            <Value on={sort === "cpu"} className="w-12">{`${p.cpu.toFixed(p.cpu < 10 ? 1 : 0)}%`}</Value>
            <Value on={sort === "ram"} className="w-16">{bytes(p.ram)}</Value>
            <Value on={sort === "gpu"} className="w-10">{`${Math.round(p.gpu)}%`}</Value>
          </div>
        ))}
      </div>
    </div>
  );
}

function Value({ on, className, children }: { on: boolean; className: string; children: string }) {
  return (
    <span className={cn("shrink-0 text-right text-12 tabular", on ? "text-fg" : "text-fg-muted", className)}>
      {children}
    </span>
  );
}

/* ---------- Helpers ---------- */

function useHistory(stats: Stats | null) {
  const ref = useRef<{ cpu: number[]; gpu: number[] }>({ cpu: [], gpu: [] });
  const last = useRef<Stats | null>(null);
  if (stats && stats !== last.current) {
    last.current = stats;
    const push = (a: number[], v: number) => [...a, v].slice(-HISTORY);
    ref.current = { cpu: push(ref.current.cpu, stats.cpu), gpu: push(ref.current.gpu, busiestGpu(stats)?.usage ?? 0) };
  }
  return ref.current;
}

/** The GPU doing the most; the dedicated one when both are idle. */
function busiestGpu(s: Stats) {
  if (s.gpus.length === 0) return null;
  return [...s.gpus].sort((a, b) => b.usage - a.usage || b.memTotal - a.memTotal)[0];
}

/** "RTX 3050 Laptop GPU" to "RTX 3050", "Radeon 660M" to "660M". */
function shortGpu(name: string) {
  return name.replace(/\b(Laptop|Graphics|GPU|Radeon|GeForce|Iris|Xe|UHD)\b/gi, "").replace(/\s+/g, " ").trim() || name;
}

function temp(t: number | null) {
  return t === null ? null : `${Math.round(t)} °C`;
}

function gb(n: number) {
  return (n / 1024 ** 3).toFixed(1);
}

function rate(n: number) {
  return `${bytes(Math.round(n))}/s`;
}
