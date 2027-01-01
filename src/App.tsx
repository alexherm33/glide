import { useEffect, useState } from "react";
import { Button } from "./components/controls";
import { TitleBar } from "./components/TitleBar";
import { Toasts } from "./components/Toasts";
import { UpdateBar } from "./components/UpdateBar";
import { DiagnosticsDialog } from "./features/diagnostics/DiagnosticsDialog";
import { HistoryDialog } from "./features/history/HistoryDialog";
import { PairDialog } from "./features/pairing/PairDialog";
import { PairPanel } from "./features/pairing/PairPanel";
import { SendPanel } from "./features/send/SendPanel";
import { ComposeDialog, ReceivedTexts } from "./features/send/Texts";
import { SettingsDialog } from "./features/settings/SettingsDialog";
import { DestinationDialog } from "./features/transfers/DestinationDialog";
import { TransferList } from "./features/transfers/TransferList";
import { useEngine } from "./hooks/useEngine";
import { useFileDrag } from "./hooks/useFileDrag";
import { useShortcuts } from "./hooks/useShortcuts";
import { useText } from "./hooks/useText";
import { useTheme } from "./hooks/useTheme";
import { useUpdateCheck } from "./hooks/useUpdateCheck";
import { useApp } from "./stores/app";

export function App() {
  useEngine();
  useTheme();
  useShortcuts();
  useUpdateCheck();
  const { dragging, target } = useFileDrag();
  const { t, language } = useText();
  const [pairing, setPairing] = useState(false);
  const loaded = useApp((s) => s.data !== null);
  const connected = useApp((s) => (s.data?.devices.length ?? 0) > 0);
  const transferring = useApp((s) => (s.data?.transfers.length ?? 0) > 0);
  const request = useApp((s) => s.data?.requests[0]);
  const destination = useApp((s) => s.destinations[0]);
  const panel = useApp((s) => s.panel);
  const composing = useApp((s) => s.composing);

  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);

  if (!loaded) return null;
  return (
    <div className="flex h-full flex-col">
      <TitleBar />
      <UpdateBar />
      <main className="flex min-h-0 flex-1 flex-col">
        <div
          className={`grid min-h-0 grid-cols-[300px_minmax(0,1fr)] gap-6 overflow-y-auto px-6 max-[700px]:grid-cols-1 max-[700px]:gap-4 max-[700px]:p-4 ${
            transferring ? "max-h-[62%] shrink-0 py-4" : "flex-1 py-6"
          }`}
        >
          {/* In a narrow window the code makes way once a device is connected. */}
          <div className={`grid ${connected && !pairing ? "max-[700px]:hidden" : ""}`}>
            <PairPanel compact={transferring} />
          </div>
          {connected && (
            <Button className="min-[701px]:hidden" onClick={() => setPairing(!pairing)}>
              {t(pairing ? "close" : "connectDevice")}
            </Button>
          )}
          <SendPanel dragging={dragging} target={target} />
        </div>
        <ReceivedTexts />
        <TransferList />
      </main>
      {panel === "settings" && <SettingsDialog />}
      {panel === "history" && <HistoryDialog />}
      {panel === "diagnostics" && <DiagnosticsDialog />}
      {composing && <ComposeDialog key={composing} />}
      {destination && <DestinationDialog key={destination.batch} request={destination} />}
      {request && <PairDialog key={request.id} request={request} />}
      <Toasts />
    </div>
  );
}
