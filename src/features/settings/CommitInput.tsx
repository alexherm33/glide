import { useState } from "react";
import { Input } from "../../components/controls";

/** Saves when the user is done typing, not on every key. */
export function CommitInput({
  label,
  value,
  placeholder,
  numeric,
  onCommit,
}: {
  label: string;
  value: string;
  placeholder: string;
  numeric?: boolean;
  onCommit: (value: string) => Promise<void>;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const commit = async () => {
    if (draft !== null && draft !== value) await onCommit(draft);
    setDraft(null);
  };
  return (
    <Input
      aria-label={label}
      className="w-44"
      inputMode={numeric ? "numeric" : undefined}
      maxLength={numeric ? 5 : 100}
      value={draft ?? value}
      placeholder={placeholder}
      onChange={(e) => setDraft(numeric ? e.target.value.replace(/\D/g, "") : e.target.value)}
      onBlur={() => void commit()}
      onKeyDown={(e) => {
        if (e.key === "Enter") void commit();
      }}
    />
  );
}
