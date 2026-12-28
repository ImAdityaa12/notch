// The plan of the day (PLAN.md section 18), as words and groups.
import { duration, timeOfDay } from "../lib/format";
import type { CalendarEvent, DayItem } from "../store/island";

/** "2026-12-31", in this PC's own time. */
export function dayText(date: Date) {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

/** This many days from now, in the morning. */
export function morning(days: number, now = new Date()) {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + days, 7).getTime();
}

/** Days until next Monday. */
export const untilMonday = (now = new Date()) => (8 - now.getDay()) % 7 || 7;

export type DayGroup = { id: "today" | "soon" | "any" | "done"; label: string; items: DayItem[] };

/** `held`: ticked a moment ago, so still where they were. */
export function groupDay(items: DayItem[], now: Date, held: ReadonlySet<string>): DayGroup[] {
  const today = dayText(now);
  const groups: DayGroup[] = [
    { id: "today", label: "Today", items: [] },
    { id: "soon", label: "Coming up", items: [] },
    { id: "any", label: "When you have time", items: [] },
    { id: "done", label: "Done today", items: [] },
  ];
  for (const i of items) groups[i.done !== held.has(i.id) ? 3 : !i.day ? 2 : i.day <= today ? 0 : 1].items.push(i);
  return groups.filter((g) => g.items.length > 0);
}

/** A mail that invites to a meeting says nothing the calendar does not. */
export function notInCalendar(items: DayItem[], events: CalendarEvent[]) {
  if (events.length === 0) return items;
  const at = new Set(events.map((e) => minuteOf(new Date(e.startMs))));
  return items.filter((i) => i.kind !== "attend" || !i.day || i.minute === null || !at.has(`${i.day}/${i.minute}`));
}
const minuteOf = (d: Date) => `${dayText(d)}/${d.getHours() * 60 + d.getMinutes()}`;

/** How long until it begins: "in 12 min", "Now", "Tomorrow". */
export function startsIn(e: CalendarEvent, now: number) {
  const left = e.startMs - now;
  if (left <= 0) return "Now";
  if (dayText(new Date(e.startMs)) !== dayText(new Date(now)) && left > 6 * 3_600_000) return "Tomorrow";
  return left < 60_000 ? `in ${Math.ceil(left / 1000)} s` : `in ${duration(Math.ceil(left / 60_000) * 60)}`;
}

/** "Google Meet · 4 people". */
export const whereAndWho = (e: CalendarEvent) =>
  [e.call ?? e.place, e.people > 1 && `${e.people} people`, e.open && "not answered yet"].filter(Boolean).join(" · ");

export const hours = (e: CalendarEvent) => `${timeOfDay(new Date(e.startMs))} to ${timeOfDay(new Date(e.endMs))}`;

/** When it is due: "Today, 16:00", "Tomorrow", "Fri 2 Jan", "3 days late". */
export function dueText({ day, minute, due }: Pick<DayItem, "day" | "minute" | "due">, now: Date) {
  if (!day) return { text: due, late: false };
  const [y, m, d] = day.split("-").map(Number);
  const date = new Date(y, m - 1, d, 0, minute ?? 0);
  // Rounded, for the days that have 23 or 25 hours.
  const days = Math.round((new Date(y, m - 1, d).getTime() - new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime()) / 86_400_000);
  const time = minute === null ? "" : `, ${date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
  if (days < 0) return { text: days === -1 ? "Since yesterday" : `${-days} days late`, late: true };
  if (days === 0) return { text: `Today${time}`, late: minute !== null && date < now };
  if (days === 1) return { text: `Tomorrow${time}`, late: false };
  return { text: `${date.toLocaleDateString([], { weekday: "short", day: "numeric", month: "short" })}${time}`, late: false };
}

export const KIND: Record<DayItem["kind"], string> = { reply: "Reply", do: "To do", pay: "Pay", attend: "Go to" };

/** Why no mails are being read for it. */
export function dayTrouble(code: string | null) {
  switch (code) {
    case null:
      return null;
    case "model":
      return "The text model is not on this PC, so only starred mails and calls are listed";
    case "offline":
      return "No connection, so new mails are not read yet";
    case "signin":
      return "An account is signed out, so its mails are not read";
    default:
      return "New mails could not be read. Trying again by itself";
  }
}
