// The plan of the day (PLAN.md sections 18 and 19) as a page. The list itself is
// the one the island shows (modules/Plan.tsx).
import { CalendarCheck } from "lucide-react";
import { useEffect } from "react";
import { DayRing, Roll } from "../island/parts";
import { Button, Toggle, icon } from "../island/ui";
import { commands } from "../lib/bridge";
import { Plan } from "../modules/Plan";
import { useDaySummary } from "../modules/Today";
import { useIsland, type DayItem } from "../store/island";
import { Card, Empty } from "./parts";
import { go, openThread, reply, toast, useDesk } from "./store";

export function Today() {
  const plan = useIsland((s) => s.settings.mail.plan);
  const accounts = useIsland((s) => s.settings.mail.accounts.length);
  const { text, done, all, empty } = useDaySummary();
  useEffect(() => commands.calendarCheck(), []);

  const look = async (i: DayItem) => {
    if (i.source === "call") return go({ at: "meetings", id: i.call });
    await openThread(i.account, i.thread, i.subject);
  };
  const answer = async (i: DayItem) => {
    await look(i);
    const { open } = useDesk.getState();
    if (open?.thread === i.thread && open.mails) reply(open, false);
  };

  return (
    <Card>
      <header className="flex h-16 shrink-0 items-center gap-3 pr-5 pl-5">
        {all > 0 && <DayRing done={done} all={all} size={28} />}
        <div className="min-w-0 flex-1">
          <h1 className="m-0 truncate text-16 font-medium text-fg">
            {new Date().toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" })}
          </h1>
          {text && <Roll className="block text-12 text-fg-muted tabular">{text}</Roll>}
        </div>
        {accounts > 0 && plan && (
          <label className="flex items-center gap-2 text-12 text-fg-2">
            Read my mails
            <Toggle label="Read my mails for the plan" checked={plan} onChange={(plan) => commands.setSettings({ mail: { plan } })} />
          </label>
        )}
      </header>
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-5 pb-5">
        <div className="mx-auto flex w-full max-w-[760px] flex-1 flex-col">
          <Plan large onOpen={(i) => void look(i)} onReply={(i) => void answer(i)} onGone={toast} />
          {accounts === 0 ? (
            <Empty glyph={<CalendarCheck {...icon} />} title="Connect Gmail first" detail="Then your meetings and what your mails ask of you show up here">
              <Button variant="primary" onClick={() => go({ at: "folder", folder: "inbox" })}>
                Connect Gmail
              </Button>
            </Empty>
          ) : (
            empty && plan && <Empty glyph={<CalendarCheck {...icon} />} title="Nothing left today" detail="Meetings, and what your mails and calls ask for, show up here" />
          )}
        </div>
      </div>
    </Card>
  );
}
