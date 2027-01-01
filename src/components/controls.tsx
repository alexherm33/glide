import type {
  ButtonHTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
  SelectHTMLAttributes,
} from "react";

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement>;

const join = (...names: (string | false | undefined)[]) => names.filter(Boolean).join(" ");

export function Button({
  variant = "plain",
  className,
  ...props
}: ButtonProps & { variant?: "plain" | "primary" | "danger" }) {
  const look = {
    plain: "border-line bg-surface hover:bg-raised",
    primary: "border-transparent bg-accent font-semibold text-on-accent hover:brightness-110",
    danger: "border-line bg-surface text-error hover:bg-raised",
  }[variant];
  return (
    <button
      type="button"
      className={join(
        "inline-flex h-8 shrink-0 items-center justify-center gap-2 rounded-md border px-3 text-sm whitespace-nowrap active:brightness-95 disabled:pointer-events-none disabled:opacity-50",
        look,
        className,
      )}
      {...props}
    />
  );
}

/** An icon with a name for screen readers and a tooltip for everyone else. */
export function IconButton({
  label,
  className,
  children,
  ...props
}: ButtonProps & { label: string }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={join(
        "grid size-8 shrink-0 place-items-center rounded-md text-muted hover:bg-raised hover:text-text disabled:pointer-events-none disabled:opacity-50",
        className,
      )}
      {...props}
    >
      {children}
    </button>
  );
}

const field = "h-8 min-w-0 rounded-md border border-line bg-surface px-2.5 text-sm text-text";

export function Input({ className, ...props }: InputHTMLAttributes<HTMLInputElement>) {
  return <input className={join(field, "selectable", className)} {...props} />;
}

export function Select({ className, ...props }: SelectHTMLAttributes<HTMLSelectElement>) {
  return <select className={join(field, "max-w-64", className)} {...props} />;
}

export function Switch({
  checked,
  label,
  disabled,
  onChange,
}: {
  checked: boolean;
  label: string;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={join(
        "flex h-5 w-10 shrink-0 items-center rounded-full border px-[3px] transition-colors disabled:opacity-40",
        checked ? "border-transparent bg-accent" : "border-muted bg-transparent",
      )}
    >
      <span
        className={join(
          "size-3 rounded-full transition-transform duration-150",
          checked ? "translate-x-[18px] bg-on-accent" : "bg-muted",
        )}
      />
    </button>
  );
}

/** A setting: text on the left, the control on the right. */
export function SettingRow({
  title,
  note,
  children,
}: {
  title: string;
  note?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex min-h-13 items-center justify-between gap-6 border-b border-line py-2.5 last:border-0">
      <div className="min-w-0">
        <div>{title}</div>
        {note && <div className="text-xs leading-4 text-muted">{note}</div>}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}
