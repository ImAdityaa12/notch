// What went wrong with an account, in plain words.
import type { MailStatus } from "../../store/island";

/** Null while the account is fine, or loading. */
export function problem(status: MailStatus): { text: string; action?: "signin" | "setup" } | null {
  switch (status) {
    case "signin":
      return { text: "Google ended this sign-in", action: "signin" };
    case "client":
      return { text: "Google does not accept the client ID", action: "setup" };
    case "api":
      return { text: "The Gmail API is off in your Google project", action: "setup" };
    case "blocked":
      return { text: "This account's admin does not allow outside apps", action: "signin" };
    case "offline":
      return { text: "No connection. Trying again by itself" };
    case "busy":
      return { text: "Gmail is not answering. Trying again by itself" };
    default:
      return null;
  }
}

export function signInError(code: string) {
  switch (code) {
    case "denied":
      return "Google was told no, so nothing was connected";
    case "scope":
      return "Google's page has a box for Gmail. Tick it, then continue";
    case "blocked":
      return "This account's admin does not allow outside apps";
    case "client":
      return "Google does not accept the client ID or its secret. Check both";
    case "api":
      return "Turn on the Gmail API in your Google project, then try again";
    case "offline":
      return "No connection to Google. Try again when you are online";
    case "timeout":
      return "The sign-in was not finished in time";
    case "vault":
      return "Windows could not save the sign-in";
    default:
      return "The sign-in did not work. Try again";
  }
}
