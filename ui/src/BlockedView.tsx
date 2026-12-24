import { useCallback, useEffect, useRef, useState } from "react";
import { RuleFacts } from "./RuleFacts";
import type { Source } from "./source";
import type { BlockedApp, BlockedApps, LiveView } from "./types";

interface Props {
  source: Source;
  search: string;
  /** A new one every second, because a block can stop working. */
  latest: LiveView | undefined;
}

export function BlockedView({ source, search, latest }: Props) {
  const [data, setData] = useState<BlockedApps>();
  const [readProblem, setReadProblem] = useState<string>();
  const [problem, setProblem] = useState<string>(); // Of the last undo.
  const [asking, setAsking] = useState<string>(); // The rule that Windows is asking about.

  const newest = useRef(0);
  const isReading = useRef(false);
  const load = useCallback(() => {
    // An answer from before an undo must not bring the app back.
    const mine = ++newest.current;
    isReading.current = true;
    return source.blockedApps().then(
      (next) => {
        if (mine !== newest.current) return;
        isReading.current = false;
        setData(next);
        setReadProblem(undefined);
      },
      (error: unknown) => {
        if (mine !== newest.current) return;
        isReading.current = false;
        setReadProblem(String(error));
      },
    );
  }, [source]);
  useEffect(() => {
    // A slow answer would otherwise always be replaced by the next question.
    if (!isReading.current) void load();
  }, [load, latest]);

  const undo = (id: string) => {
    setAsking(id);
    setProblem(undefined);
    void source
      .unblockApp(id)
      .catch((error: unknown) => setProblem(String(error)))
      .then(() => {
        setAsking(undefined);
        return load();
      });
  };

  const wanted = search.trim().toLowerCase();
  const apps = (data?.apps ?? []).filter(({ app, rule }) =>
    [app, rule.program, rule.name].join("\n").toLowerCase().includes(wanted),
  );

  return (
    <div className="alerts">
      {problem && (
        <p className="warning" role="alert">
          Still blocked: {problem}.
        </p>
      )}
      {readProblem && (
        <p className="warning" role="alert">
          Couldn't read the firewall rules: {readProblem}.
        </p>
      )}
      {!data && !readProblem && <p className="notice">Reading the firewall rules…</p>}
      {data && apps.length === 0 && (
        <p className="notice">
          {data.apps.length === 0
            ? "Mukhbir isn't blocking anything. To block an app, choose one of its connections."
            : "No blocked app matches."}
        </p>
      )}
      {data && data.apps.length > 0 && !data.canChange && (
        <p className="warning">Undo works only when Mukhbir is installed in Program Files.</p>
      )}
      <ul className="cards">
        {apps.map((app) => (
          <Blocked
            key={app.id}
            app={app}
            isAsking={asking === app.id}
            canUndo={!!data?.canChange && asking === undefined}
            onUndo={() => undo(app.id)}
          />
        ))}
      </ul>
      <details>
        <summary>What blocking can't do</summary>
        <ul>
          <li>It blocks one program file. A copy, or a new version in another folder, isn't blocked.</li>
          <li>A blocked app can still ask another program, such as your browser, to go online for it.</li>
          <li>Other devices can still connect to a blocked app, if your firewall allows that.</li>
          <li>Programs on this computer can still talk to each other.</li>
          <li>Another security program with its own firewall can get in the way. Mukhbir tells you if it notices.</li>
        </ul>
        <p>Uninstalling Mukhbir removes all of its rules. Updating it doesn't.</p>
      </details>
    </div>
  );
}

interface BlockedProps {
  app: BlockedApp;
  isAsking: boolean;
  canUndo: boolean;
  onUndo: () => void;
}

function Blocked({ app: { app, rule, since, failed, status, isProblem }, isAsking, canUndo, onUndo }: BlockedProps) {
  return (
    <li className={isProblem ? "serious" : undefined}>
      <div>
        <h2>{app}</h2>
        <p>{status}</p>
        {failed !== null && <p>It went online at {new Date(failed).toLocaleString()}.</p>}
        <p className="address">{rule.program}</p>
        {since !== null && <p className="muted">Since {new Date(since).toLocaleString()}</p>}
        <details>
          <summary>The rule</summary>
          <RuleFacts rule={rule} />
        </details>
      </div>
      <button type="button" aria-label={`Undo the block of ${app}`} disabled={!canUndo} onClick={onUndo}>
        {isAsking ? "Waiting for Windows…" : "Undo"}
      </button>
    </li>
  );
}
