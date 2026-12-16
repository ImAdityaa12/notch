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
