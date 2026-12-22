import { useCallback, useEffect, useState } from "react";
import { count } from "./rows";
import type { Source } from "./source";
import type { AlertRow, Alerts, KnownApp, LiveView } from "./types";

/** Muting is about scripts, so only these alerts offer it. */
const ABOUT_SCRIPTS = ["newScript", "unidentifiedScript"];

interface Props {
  source: Source;
  search: string;
  /** A new one every second. An alert can change after it appears, such as once its publisher is known. */
  latest: LiveView | undefined;
}

export function AlertsView({ source, search, latest }: Props) {
  const [data, setData] = useState<Alerts>();
  const [readProblem, setReadProblem] = useState<string>();
  const [problem, setProblem] = useState<string>(); // Of the last thing you clicked.

  const load = useCallback(
    () =>
      source.alerts().then(
        (next) => {
          setData(next);
          setReadProblem(undefined);
        },
        (error: unknown) => setReadProblem(String(error)),
      ),
    [source],
  );
  useEffect(() => void load(), [load, latest]);

  const run = (action: Promise<unknown>) =>
    void action.then(
      () => {
        setProblem(undefined);
        return load();
      },
      (error: unknown) => setProblem(String(error)),
    );
  const mute = (appId: number, muted: boolean) => run(source.muteApp(appId, muted));

  const wanted = search.trim().toLowerCase();
  const has = (texts: (string | null)[]) => texts.join("\n").toLowerCase().includes(wanted);
  const alerts = (data?.alerts ?? []).filter(({ title, text, path }) => has([title, text, path]));
  const known = (data?.known ?? []).filter(({ name, path, publisher, scripts }) =>
    has([name, path, publisher, ...scripts]),
  );

  return (
    <div className="alerts">
      <div className="bar">
        <button
          type="button"
          disabled={!data?.alerts.length}
          onClick={() => run(source.dismissAlerts(null))}
        >
          Dismiss all
        </button>
        <StartWithWindows source={source} />
      </div>
      {problem && (
        <p className="warning" role="alert">
          That didn't work: {problem}.
        </p>
      )}
      {readProblem && (
        <p className="warning" role="alert">
          Couldn't read the alerts: {readProblem}.
        </p>
      )}
      {!data && !readProblem && <p className="notice">Reading the alerts…</p>}
      {data && alerts.length === 0 && (
        <p className="notice">
          {data.alerts.length === 0
            ? "Nothing new. You'll see an alert here when a new app or script goes online."
            : "No alert matches."}
        </p>
      )}
      <ul className="cards">
        {alerts.map((alert) => (
          <Alert key={alert.id} alert={alert} onMute={mute} onDismiss={() => run(source.dismissAlerts(alert.id))} />
        ))}
      </ul>
      {data && (
        <details>
          <summary>{count(data.known.length, "app")} seen before</summary>
          <p className="muted">
            These don't cause a "new app" alert. Check that you recognise the ones marked "from the start": they were
            already here when alerts began.
          </p>
          {known.length > 0 && <KnownApps apps={known} onMute={mute} />}
        </details>
      )}
      <details>
        <summary>What alerts can miss</summary>
        <ul>
          <li>Apps that are online for less than a second, because Mukhbir looks once a second.</li>
          <li>Apps that use only UDP, which includes some calls, games and browser traffic.</li>
          <li>Changes inside a script or package that Mukhbir already knows.</li>
          <li>An unsigned app that is replaced by another unsigned app in the same place.</li>
          <li>
            A replaced app whose file can't be read. It says "couldn't check" in the list above, but gives no alert.
          </li>
          <li>A replaced app that hides itself and then puts the real file back.</li>
          <li>Harmful software that runs as you and tells Windows to trust its own certificate.</li>
          <li>Anything that happens while Mukhbir isn't running.</li>
        </ul>
        <p>
          Windows notifications arrive about five seconds late, so that several new apps can share one. After a
          notification about a program's scripts, the next one waits up to three minutes. This page shows them at once.
        </p>
      </details>
    </div>
  );
}

interface AlertProps {
  alert: AlertRow;
  onMute: (appId: number, muted: boolean) => void;
  onDismiss: () => void;
}

function Alert({ alert: { kind, title, text, path, created, appId, muted }, onMute, onDismiss }: AlertProps) {
  const isSerious = ["publisherChanged", "signatureLost", "signatureInvalid"].includes(kind);
  return (
    <li className={isSerious ? "serious" : undefined}>
      <div>
        <h2>{title}</h2>
        <p>{text}</p>
        {path && <p className="address">{path}</p>}
        <p className="muted">{new Date(created).toLocaleString()}</p>
      </div>
      {appId !== null && ABOUT_SCRIPTS.includes(kind) && (
        <MuteButton name="this program" muted={muted} onChange={(next) => onMute(appId, next)} />
      )}
      <button type="button" onClick={onDismiss}>
        Dismiss
      </button>
    </li>
  );
}

function KnownApps({ apps, onMute }: { apps: KnownApp[]; onMute: (appId: number, muted: boolean) => void }) {
  return (
    <table>
      <thead>
        <tr>
          <th>App</th>
          <th>Publisher</th>
          <th>Seen since</th>
          <th>Scripts</th>
        </tr>
      </thead>
      <tbody>
        {apps.map((app) => (
          <tr key={app.id}>
            <td className="app" title={app.path ?? undefined}>
              {app.name}
              <div className="muted">{app.path ?? "Windows hides where it is"}</div>
            </td>
            <td>{publisher(app)}</td>
            <td>
              {app.baseline
                ? "From the start"
                : app.firstSeen !== null && new Date(app.firstSeen).toLocaleDateString()}
            </td>
            <td>
              {app.scripts.map((script) => (
                <div key={script} className="app" title={script}>
                  {script}
                </div>
              ))}
              {(app.scripts.length > 0 || app.muted) && (
                <MuteButton name={app.name} muted={app.muted} onChange={(muted) => onMute(app.id, muted)} />
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function publisher({ signature, publisher, checkFailed }: KnownApp): string {
  const names = {
    signed: publisher ?? "Signed",
    unsigned: "Not signed",
    invalid: "Signature not trusted",
    notChecked: "Couldn't check",
  };
  const name = names[signature];
  return checkFailed && signature !== "notChecked" ? `${name} (couldn't check again)` : name;
}

interface MuteProps {
  name: string;
  muted: boolean;
  onChange: (muted: boolean) => void;
}

function MuteButton({ name, muted, onChange }: MuteProps) {
  return (
    <button
      type="button"
      aria-label={`${muted ? "Unmute" : "Mute"} scripts from ${name}`}
      title="Muting stops notifications about its scripts. You're still told when its publisher or signature changes."
      onClick={() => onChange(!muted)}
    >
      {muted ? "Unmute scripts" : "Mute scripts"}
    </button>
  );
}

function StartWithWindows({ source }: { source: Source }) {
  const [on, setOn] = useState<boolean | null>(null);
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    source.startWithWindows().then(setOn, (error: unknown) => setProblem(String(error)));
  }, [source]);

  const change = (next: boolean) =>
    source.setStartWithWindows(next).then(
      () => {
        setOn(next);
        setProblem(undefined);
      },
      (error: unknown) => setProblem(String(error)),
    );

  return (
    <>
      {/* It's null in a copy that isn't installed. */}
      {on !== null && (
        <label>
          <input type="checkbox" checked={on} onChange={(event) => void change(event.target.checked)} /> Start with
          Windows
        </label>
      )}
      {problem && <span role="alert">Couldn't change "Start with Windows": {problem}.</span>}
    </>
  );
}
