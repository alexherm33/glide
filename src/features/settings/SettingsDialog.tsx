import { useState } from "react";
import { Dialog } from "../../components/Dialog";
import { useText, type Key } from "../../hooks/useText";
import { useApp } from "../../stores/app";
import { AboutTab } from "./AboutTab";
import { GeneralTab } from "./GeneralTab";
import { KeyboardTab } from "./KeyboardTab";
import { NetworkTab } from "./NetworkTab";
import { PrivacyTab } from "./PrivacyTab";
import { TransfersTab } from "./TransfersTab";

const TABS = [
  ["general", GeneralTab],
  ["transfersTab", TransfersTab],
  ["networkTab", NetworkTab],
  ["privacyTab", PrivacyTab],
  ["shortcutsTab", KeyboardTab],
  ["about", AboutTab],
] as const satisfies readonly (readonly [Key, () => React.ReactNode])[];

/** Every change is saved at once, so there is no separate save button. */
export function SettingsDialog() {
  const { t } = useText();
  const open = useApp((s) => s.open);
  const [active, setActive] = useState<Key>("general");
  const Content = TABS.find(([key]) => key === active)?.[1] ?? GeneralTab;
  return (
    <Dialog wide title={t("settings")} onClose={() => open(null)}>
      <div className="flex min-h-0 flex-1 max-[560px]:flex-col">
        <nav
          aria-label={t("settings")}
          className="flex w-48 shrink-0 flex-col gap-0.5 px-3 max-[560px]:w-full max-[560px]:flex-row max-[560px]:overflow-x-auto max-[560px]:pb-2"
        >
          {TABS.map(([key]) => (
            <button
              key={key}
              type="button"
              aria-current={key === active ? "page" : undefined}
              onClick={() => setActive(key)}
              className={`h-9 shrink-0 rounded-md px-3 text-left whitespace-nowrap ${
                key === active
                  ? "bg-raised font-semibold"
                  : "text-muted hover:bg-raised hover:text-text"
              }`}
            >
              {t(key)}
            </button>
          ))}
        </nav>
        <div className="min-w-0 flex-1 overflow-y-auto pr-5 pb-4 pl-4">
          <Content />
        </div>
      </div>
    </Dialog>
  );
}
