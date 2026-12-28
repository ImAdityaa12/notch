// What marks a mail as one account's: its color and short name.
import { Button } from "../../island/ui";
import { commands } from "../../lib/bridge";
import { cn } from "../../lib/format";
import { useIsland, type Mail, type MailAccount, type MailColor } from "../../store/island";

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

/** Signs in to one account. While Google's page waits for the person, pressing
 *  it opens that page again. */
export function SignInButton({ email, label, variant, className }: { email: string; label: string; variant?: "primary"; className?: string }) {
  const waiting = useIsland((s) => !!s.mail?.signIn.waiting && s.mail.signIn.email === email);
  return (
    <Button
      variant={waiting ? "secondary" : variant}
      className={cn("shrink-0 px-3", className)}
      title={waiting ? "Open Google's page again" : undefined}
      onClick={() => commands.mailSignIn(email)}
    >
      {waiting ? "Open again" : label}
    </Button>
  );
}

/** These mails grouped by account, in the accounts' order. */
export function byAccount(accounts: MailAccount[], mails: Mail[]) {
  return accounts
    .map((account) => ({ account, mails: mails.filter((m) => m.account === account.email) }))
    .filter((g) => g.mails.length > 0);
}
