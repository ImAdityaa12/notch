// Small pieces the large window is made of.
import { motion } from "motion/react";
import { useId, type ReactNode } from "react";
import { enter, glide } from "../island/motion";
import { Roll } from "../island/parts";
import { cn } from "../lib/format";

/** "Priya Shah" is PS, "priya@example.com" is P. */
export function initials(name: string) {
  const words: string[] = name.split("@")[0].match(/[\p{L}\p{N}]+/gu) ?? [];
  const pick = words.length > 1 ? [words[0], words[words.length - 1]] : words;
  return pick.map((w) => Array.from(w)[0].toUpperCase()).join("") || "?";
}

export function Avatar({ name, className }: { name: string; className?: string }) {
  return (
    <span
      aria-hidden
      className={cn("grid size-8 shrink-0 place-items-center rounded-full bg-raised-3 text-12 font-medium text-fg-2", className)}
    >
      {initials(name)}
    </span>
  );
}

/** The one large card beside the navigation. */
export function Card({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <section className={cn("flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-[20px] bg-raised", className)}>
      {children}
    </section>
  );
}

/** Tabs in one pill, with how many are behind each. */
export function Tabs<T extends string>({
  label,
  tabs,
  value,
  onChange,
}: {
  label: string;
  tabs: { id: T; label: string; count?: number }[];
  value: T;
  onChange: (id: T) => void;
}) {
  const id = useId();
  return (
    <div role="group" aria-label={label} className="flex shrink-0 gap-0.5 rounded-[10px] bg-raised p-0.5">
      {tabs.map((t) => (
        <button
          key={t.id}
          type="button"
          aria-pressed={t.id === value}
          onClick={() => onChange(t.id)}
          className={cn(
            "relative flex h-7 items-center gap-1.5 rounded-lg px-3 text-13 transition-colors duration-150 ease-out",
            t.id === value ? "text-fg" : "text-fg-2 hover:text-fg",
          )}
        >
          {t.id === value && <motion.span layoutId={id} aria-hidden transition={glide} className="absolute inset-0 rounded-lg bg-raised-3" />}
          <span className="relative">{t.label}</span>
          {!!t.count && <Roll className="text-12 text-fg-muted tabular">{String(t.count)}</Roll>}
        </button>
      ))}
    </div>
  );
}

export function Empty({ glyph, title, detail, children }: { glyph: ReactNode; title: string; detail?: string; children?: ReactNode }) {
  return (
    <motion.div {...enter(0, { y: 12 })} className="flex flex-1 flex-col items-center justify-center gap-2 px-6 py-16 text-center">
      <span className="grid size-10 place-items-center rounded-xl bg-raised-2 text-fg-muted">{glyph}</span>
      <p className="m-0 text-14 font-medium text-fg">{title}</p>
      {detail && <p className="m-0 max-w-[360px] text-13 text-balance text-fg-muted">{detail}</p>}
      {children && <div className="mt-2 flex gap-2">{children}</div>}
    </motion.div>
  );
}

/** "14:32" today, "Tue" this week, "4 Jan", "4 Jan 2026". */
export function shortDate(ms: number, now = Date.now()) {
  const d = new Date(ms);
  const today = new Date(now);
  if (d.toDateString() === today.toDateString()) return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (now - ms < 6 * 86_400_000) return d.toLocaleDateString([], { weekday: "short" });
  const year = d.getFullYear() === today.getFullYear() ? undefined : "numeric";
  return d.toLocaleDateString([], { day: "numeric", month: "short", year });
}

export const longDate = (ms: number) =>
  new Date(ms).toLocaleString([], { weekday: "short", day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
