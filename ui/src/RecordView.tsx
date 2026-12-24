import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ReportView } from "./ReportView";
import type { Source } from "./source";
import type { LiveView, RecordingStatus, Report, SavedRecording } from "./types";

interface Props {
  source: Source;
  /** A new one every second. */
  latest: LiveView | undefined;
}

/** Reads something again and again. A slow old answer never replaces a newer one. */
function useNewest<T>(read: () => Promise<T>, show: (answer: T) => void, fail: (error: unknown) => void) {
  const newest = useRef(0);
  const applied = useRef(0);
  const handlers = useRef({ show, fail });
  useEffect(() => {
    handlers.current = { show, fail };
  });
  return useCallback(() => {
    const own = ++newest.current;
    const ifNewest = (action: () => void) => {
      if (own <= applied.current) return;
      applied.current = own;
      action();
    };
    return read().then(
      (answer) => ifNewest(() => handlers.current.show(answer)),
      (error: unknown) => ifNewest(() => handlers.current.fail(error)),
    );
  }, [read]);
}

export function RecordView({ source, latest }: Props) {
  const [status, setStatus] = useState<RecordingStatus>();
  const [saved, setSaved] = useState<SavedRecording[]>([]);
  const [open, setOpen] = useState<{ id: number; report: Report }>();
  const [also, setAlso] = useState(""); // The ID of one of the app's connections.
  const [problem, setProblem] = useState<string>();
  const [statusProblem, setStatusProblem] = useState<string>(); // Goes away when reading works again.
  const [isBusy, setIsBusy] = useState(false); // From a click until its answer.

  const showProblem = (error: unknown) => setProblem(String(error));
  const showStatus = (answer: RecordingStatus) => {
    setStatus(answer);
    setStatusProblem(undefined);
  };
  const readStatus = useNewest(source.recordingStatus, showStatus, (error) => setStatusProblem(String(error)));
  const readSaved = useNewest(source.recordings, setSaved, showProblem);
  useEffect(() => {
    void readStatus();
    const timer = setInterval(() => void readStatus(), 1000);
    return () => clearInterval(timer);
  }, [readStatus]);
  useEffect(() => void readSaved(), [readSaved]);

  // One connection stands for each app.
  const apps = useMemo(() => {
    const found = new Map<string, { id: string; name: string }>();
    for (const { id, appName, appPath } of latest?.connections ?? []) {
      if (appName && appPath && !found.has(appPath)) found.set(appPath, { id, name: appName });
    }
    return [...found].map(([path, app]) => ({ path, ...app })).sort((a, b) => a.name.localeCompare(b.name));
  }, [latest]);
  const alsoRow = apps.find(({ path }) => path === also)?.id ?? null;

  const act = (action: () => Promise<unknown>) => {
    setIsBusy(true);
    setProblem(undefined);
    void action()
      .catch((error: unknown) => setProblem(String(error)))
      .then(readStatus)
      .then(() => setIsBusy(false));
  };
  const start = () => {
    setOpen(undefined);
    act(() => source.startRecording(alsoRow));
  };
  const stop = () =>
    act(async () => {
      setOpen(await source.stopRecording());
      await readSaved();
    });
  const show = (id: number) => act(async () => setOpen({ id, report: await source.recording(id) }));

  const state = status?.state ?? "idle";
  return (
    <div className="alerts record">
      {(problem ?? statusProblem) && (
        <p className="warning" role="alert">
          It didn't work: {problem ?? statusProblem}.
        </p>
      )}
      {state === "unsaved" && (
        <section>
          <p className="warning">
            The last recording couldn't be saved. Free some disk space and try again. Starting a new recording throws it
            away.
          </p>
          <button type="button" disabled={isBusy} onClick={stop}>
            Try saving again
          </button>
        </section>
      )}
      {(state === "idle" || state === "unsaved") && !open && (
        <section>
          <p>
            Mukhbir opens a terminal for you and records everything you install in it: which programs run, and which
            servers they contact. Windows asks for permission first. The terminal itself has no admin rights.
          </p>
          <label>
            Also record an app that's already open{" "}
            <select value={alsoRow === null ? "" : also} onChange={(event) => setAlso(event.target.value)}>
              <option value="">None</option>
              {apps.map(({ path, name }) => (
                <option key={path} value={path}>
                  {name}
                </option>
              ))}
            </select>
          </label>{" "}
          <button type="button" disabled={!status || status.problem !== null || isBusy} onClick={start}>
            {isBusy ? "Waiting for Windows…" : "Start recording"}
          </button>
          {status?.problem && <p className="muted">You can't record now: {status.problem}.</p>}
        </section>
      )}
      {state === "starting" && (
        <p className="notice" role="status">
          Waiting for Windows, then testing that nothing gets missed…
        </p>
      )}
      {state === "recording" && (
        <section className="recording" role="status">
          <p>
            <strong>Recording</strong> since {new Date(status?.since ?? 0).toLocaleTimeString()}. Install what you like in the
            terminal that opened, and then press Stop.
          </p>
          {status?.hasEnded && (
            <p className="warning">The recording stopped by itself. Press Stop to see what it caught.</p>
          )}
          <button type="button" className="danger" disabled={isBusy} onClick={stop}>
            {isBusy ? "Collecting the last events…" : "Stop"}
          </button>
        </section>
      )}
      {state === "finishing" && (
        <p className="notice" role="status">
          Collecting the last events…
        </p>
      )}

      {open && <ReportView source={source} id={open.id} report={open.report} onClose={() => setOpen(undefined)} />}
      {!open && (
        <section>
          <h3>Earlier recordings</h3>
          {saved.length === 0 && <p className="muted">None yet. They are deleted after 90 days.</p>}
          <ul>
            {saved.map(({ id, started }) => (
              <li key={id}>
                <button type="button" className="plain" disabled={isBusy} onClick={() => show(id)}>
                  {new Date(started).toLocaleString()}
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}
      <details>
        <summary>What a recording can't see</summary>
        <ul>
          <li>What was sent. It shows where a connection went, not what was in it.</li>
          <li>Connections that nobody answered. Windows doesn't report those, but the name may still show up.</li>
          <li>Work handed to something already running, such as a Windows service, Docker or WSL.</li>
          <li>Anything after you press Stop, such as code that runs when you first use a package.</li>
          <li>Whether a familiar server, such as GitHub, is used for something bad.</li>
          <li>Names that a program looks up in its own way. Such a program can also claim a false name.</li>
        </ul>
        <p>
          "New" means never seen by Mukhbir. Names only come from recordings, so your first few will call almost
          everything new.
        </p>
      </details>
    </div>
  );
}
