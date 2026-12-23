// What marks a mail as one account's: its color and short name.
import { cn } from "../../lib/format";
import type { Mail, MailAccount, MailColor } from "../../store/island";

const COLOR: Record<MailColor, string> = {
  sky: "bg-acct-sky",
  amber: "bg-acct-amber",
  violet: "bg-acct-violet",
  teal: "bg-acct-teal",
  rose: "bg-acct-rose",
  lime: "bg-acct-lime",
};

export function AccountDot({ color, className }: { color: MailColor; className?: string }) {
  return <span aria-hidden className={cn("size-2 shrink-0 rounded-full", COLOR[color], className)} />;
}

/** These mails grouped by account, in the accounts' order. */
export function byAccount(accounts: MailAccount[], mails: Mail[]) {
  return accounts
    .map((account) => ({ account, mails: mails.filter((m) => m.account === account.email) }))
    .filter((g) => g.mails.length > 0);
}
