import { useEffect, useState } from "react";
import { ConnectionTable } from "./ConnectionTable";
import type { Source } from "./source";
import type { ConnectionRow, HistoryPage } from "./types";

const TYPING_PAUSE_MS = 200;

type Result = { status: "loading" } | { status: "ready"; page: HistoryPage } | { status: "failed"; message: string };

interface Props {
  source: Source;
  search: string;
  hideHomeNetwork: boolean;
  groupByApp: boolean;
  selectedId: string | undefined;
  onSelect: (row: ConnectionRow) => void;
  onDeleted: () => void;
  onShowBlocked: () => void;
}

export function HistoryView(props: Props) {
  const { source, search, hideHomeNetwork, groupByApp, selectedId, onSelect, onDeleted, onShowBlocked } = props;
  const [stillBlocked, setStillBlocked] = useState<string[]>([]);
  const [result, setResult] = useState<Result>({ status: "loading" });
  const [version, setVersion] = useState(0);
  const refresh = () => setVersion((old) => old + 1);

  useEffect(() => {
    let isOld = false;
    const timer = setTimeout(() => {
      source.history(search, hideHomeNetwork).then(
        (page) => !isOld && setResult({ status: "ready", page }),
        (error: unknown) => !isOld && setResult({ status: "failed", message: String(error) }),
      );
    }, TYPING_PAUSE_MS);
    // An answer to an earlier search must not replace a newer one.
    return () => {
      isOld = true;
      clearTimeout(timer);
    };
  }, [source, search, hideHomeNetwork, version]);

  const rows = result.status === "ready" ? result.page.rows : [];

  return (
    <>
      <div className="bar">
        <button type="button" onClick={refresh}>
          Refresh
        </button>
        <DeleteEverything
          source={source}
          onDeleted={() => {
            setResult({ status: "loading" }); // The old rows no longer exist.
            refresh();
            onDeleted();
            // A list that can't be read is reported on the page about blocks.
            source.blockedApps().then(({ apps }) => setStillBlocked(apps.map(({ app }) => app)), () => undefined);
          }}
        />
      </div>
      {stillBlocked.length > 0 && (
        <p className="warning" role="status">
          Still blocked: {stillBlocked.join(", ")}. Deleting the history doesn't change the firewall.{" "}
          <button type="button" onClick={onShowBlocked}>
            Undo blocks…
          </button>
        </p>
      )}
      {result.status === "loading" && <p className="notice">Reading the history…</p>}
      {result.status === "failed" && (
        <p className="notice" role="alert">
          Couldn't read the history: {result.message}.
        </p>
      )}
      {result.status === "ready" && rows.length === 0 && <p className="notice">Nothing in the history matches.</p>}
      {rows.length > 0 && (
        <ConnectionTable
          rows={rows}
          kind="history"
          groupByApp={groupByApp}
          selectedId={selectedId}
          onSelect={onSelect}
        />
      )}
      {result.status === "ready" && result.page.more && (
        <p className="notice">Only the newest matches are shown. Search to find older ones.</p>
      )}
    </>
  );
}

function DeleteEverything({ source, onDeleted }: { source: Source; onDeleted: () => void }) {
  const [step, setStep] = useState<"idle" | "asking" | "deleting">("idle");
  const [problem, setProblem] = useState<string>();

  async function run() {
    setStep("deleting");
    setProblem(undefined);
    try {
      await source.deleteEverything();
      onDeleted();
    } catch (error) {
      setProblem(String(error));
    }
    setStep("idle");
  }

  if (step === "idle") {
    return (
      <>
        <button type="button" onClick={() => setStep("asking")}>
          Delete everything…
        </button>
        {problem && <span role="alert">Couldn't delete the history: {problem}.</span>}
      </>
    );
  }
  return (
    <div role="group" aria-label="Delete everything" className="bar">
      <span>
        Delete all history, alerts, muted apps, the list of apps, publishers and servers seen before, and your settings?
        This can't be undone. Apps that are online now will be recorded again, and count as known without an alert.
        Blocked apps stay blocked.
      </span>
      <button type="button" className="danger" disabled={step === "deleting"} onClick={() => void run()}>
        Yes, delete
      </button>
      <button type="button" disabled={step === "deleting"} onClick={() => setStep("idle")}>
        Cancel
      </button>
    </div>
  );
}
