// Small shared controls. Radii follow the nested rule: panel 28, padding 16,
// so controls inside sit at 8 to 12.
import type { ButtonHTMLAttributes, ReactNode } from "react";
import { cn } from "../lib/format";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement>;

const press =
  "transition-[background-color,color,scale] duration-150 ease-out active:scale-[0.97] disabled:pointer-events-none disabled:opacity-40";

export function IconButton({
  label,
  className,
  children,
  ...rest
}: ButtonProps & { label: string; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cn(
        "grid size-8 shrink-0 place-items-center rounded-[10px] text-fg-2 hover:bg-raised-2 hover:text-fg",
        press,
        className,
      )}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Button({
  variant = "secondary",
  className,
  ...rest
}: ButtonProps & { variant?: "primary" | "secondary" }) {
  return (
    <button
      type="button"
      className={cn(
        "h-8 rounded-[10px] px-4 text-13 font-medium",
        variant === "primary"
          ? "bg-fg text-island shadow-[inset_0_1px_0_rgb(255_255_255/0.12)] hover:bg-white"
          : "bg-raised-2 text-fg shadow-[inset_0_0_0_1px_var(--color-hairline)] hover:bg-raised-3",
        press,
        className,
      )}
      {...rest}
    />
  );
}

export function Chip({
  selected,
  className,
  ...rest
}: ButtonProps & { selected: boolean }) {
  return (
    <button
      type="button"
      aria-pressed={selected}
      className={cn(
        "h-7 rounded-lg px-3 text-13",
        selected
          ? "bg-raised-2 text-fg shadow-[inset_0_0_0_1px_var(--color-hairline)]"
          : "text-fg-2 hover:bg-raised hover:text-fg",
        press,
        className,
      )}
      {...rest}
    />
  );
}

/** lucide props used everywhere: one size, one stroke. */
export const icon = { size: 16, strokeWidth: 1.5 } as const;

/** On/off switch. Monochrome like the primary button: the one accent color
 *  stays reserved for what is live. */
export function Toggle({
  checked,
  onChange,
  label,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative h-5 w-8 shrink-0 rounded-full transition-colors duration-150 ease-out",
        checked ? "bg-fg" : "bg-raised-3",
      )}
    >
      <span
        className={cn(
          "absolute top-0.5 left-0.5 size-4 rounded-full transition-[translate,background-color] duration-200 ease-out",
          checked ? "translate-x-3 bg-island" : "translate-x-0 bg-fg-2",
        )}
      />
    </button>
  );
}

/** One key of a shortcut. `down` presses it in for a moment, so the key
 *  just used on the keyboard answers on screen. */
export function Keycap({ children, down = false }: { children: ReactNode; down?: boolean }) {
  return (
    <kbd
      className={cn(
        "grid h-5 min-w-5 place-items-center rounded-md px-1 font-sans text-12 leading-none text-fg-2 transition-[translate,background-color] duration-100 ease-out",
        down
          ? "translate-y-px bg-raised-3 shadow-[inset_0_0_0_1px_var(--color-hairline)]"
          : "bg-raised-2 shadow-[inset_0_0_0_1px_var(--color-hairline),0_1px_0_var(--color-hairline)]",
      )}
    >
      {children}
    </kbd>
  );
}

/** "Ctrl+Shift+K" as keycaps. */
export function Shortcut({ combo }: { combo: string }) {
  return (
    <span className="flex gap-1">
      {combo.split("+").map((k, i) => (
        <Keycap key={i}>{k}</Keycap>
      ))}
    </span>
  );
}
