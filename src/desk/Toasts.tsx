// What just happened, at the bottom center: a mail on its way, which can be
// taken back for five seconds, or a change that can be undone.
import { Check, CircleAlert, Send } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import type { ReactNode } from "react";
import { useAlign } from "../island/Glass";
import { glide, sheet } from "../island/motion";
import { Surface } from "../island/parts";
import { Button, icon } from "../island/ui";
import { cn } from "../lib/format";
import { useNow } from "../lib/hooks";
import { useIsland, type Outgoing } from "../store/island";
import { sendAgain, unsend, useDesk } from "./store";

const WHY: Record<string, string> = {
  offline: "There is no connection",
  busy: "Gmail did not answer",
  signin: "This account is signed out",
  refused: "Gmail does not take this mail",
  file: "One of its files cannot be read any more",
  gone: "The mail it answers is gone",
  unsure: "The connection dropped, so it may have gone out. Notch looks in Sent first when you try again",
};

export function Toasts() {
  const toast = useDesk((s) => s.toast);
  const outgoing = useIsland((s) => s.outgoing);
  // Not over the Send button of the next mail.
  const writing = useDesk((s) => s.drafts.length > 0 && !s.minimized);
  return (
    <div role="status" className={cn("pointer-events-none fixed inset-x-0 z-30 flex flex-col items-center gap-2", writing ? "top-16" : "bottom-6")}>
      <AnimatePresence>
        {outgoing.map((o) => (
          <Pill key={`o${o.id}`}>
            <Mail mail={o} />
          </Pill>
        ))}
        {toast && (
          <Pill key={toast.id}>
            <span className="text-13 text-fg">{toast.text}</span>
            {toast.undo && (
              <Button
                className="h-7 px-3"
                onClick={() => {
                  toast.undo?.();
                  useDesk.setState((s) => (s.toast?.id === toast.id ? { toast: null } : s));
                }}
              >
                {toast.label}
              </Button>
            )}
          </Pill>
        )}
      </AnimatePresence>
    </div>
  );
}

function Pill({ children }: { children: ReactNode }) {
  const align = useAlign();
  return (
    <motion.div
      layout="position"
      variants={sheet}
      initial="hidden"
      animate="shown"
      exit="hidden"
      transition={{ layout: glide }}
      onUpdate={align}
      onLayoutAnimationComplete={align}
      className="pointer-events-auto relative max-w-[560px] rounded-[14px] shadow-[0_12px_32px_rgb(0_0_0/0.5)]"
    >
      <Surface lift="bg-raised-3" />
      <div className="relative flex min-h-11 items-center gap-3 py-2 pr-2 pl-4">{children}</div>
    </motion.div>
  );
}

function Mail({ mail: o }: { mail: Outgoing }) {
  const waiting = o.state === "waiting";
  const now = useNow(200, waiting);
  const to = o.to.length > 1 ? `${o.to[0]} and ${o.to.length - 1} more` : (o.to[0] ?? "");
  if (o.state === "failed") {
    return (
      <>
        <CircleAlert {...icon} className="shrink-0 text-danger" />
        <span className="min-w-0 flex-1 text-13">
          <span className="block truncate text-fg">Not sent to {to}</span>
          <span className="block text-12 text-fg-2">{WHY[o.reason ?? ""] ?? WHY.busy}</span>
        </span>
        <Button className="h-7 px-3" onClick={() => void unsend(o.id)}>
          Edit
        </Button>
        <Button variant="primary" className="h-7 px-3" onClick={() => sendAgain(o.id)}>
          Try again
        </Button>
      </>
    );
  }
  return (
    <>
      {o.state === "sent" ? <Check {...icon} className="shrink-0 text-live" /> : <Send {...icon} className="shrink-0 text-fg-2" />}
      <span className="min-w-0 truncate pr-2 text-13 text-fg">
        {o.state === "sent" ? "Sent" : "Sending"} to {to}
      </span>
      {waiting && (
        <Button className="h-7 px-3 tabular" onClick={() => void unsend(o.id)}>
          Undo {Math.max(1, Math.ceil((o.endsMs - now) / 1000))}
        </Button>
      )}
    </>
  );
}
