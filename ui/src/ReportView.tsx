import { useState } from "react";
import type { Source } from "./source";
import type { RecordedProcess, RecordedServer, Report } from "./types";

interface Props {
  source: Source;
  id: number;
  report: Report;
  onClose: () => void;
}

/** What an install did. The most important things come first. */
export function ReportView({ source, id, report, onClose }: Props) {
  const { incomplete, summary, servers, processes, unrelated } = report;
  return (
    <article aria-label="Report">
      {incomplete.length > 0 && (
        <div className="incomplete" role="alert">
          <h2>INCOMPLETE</h2>
          <p>This report may be missing something.</p>
          <ul>
            {incomplete.map((reason) => (
              <li key={reason}>{reason}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="title">
        <h2>Recorded {new Date(report.started).toLocaleString()}</h2>
        <button type="button" onClick={onClose}>
          Close report
        </button>
      </div>
      {summary.map((line) => (
        <p key={line}>{line}</p>
      ))}

      <h3>Servers</h3>
      {servers.length === 0 && <p className="muted">It contacted no other computer.</p>}
      <ul className="cards">
        {servers.map((server) => (
          <Server key={server.name} server={server} processes={processes} />
        ))}
      </ul>

      <h3>What ran</h3>
      <ul className="tree">
        {processes.map((process, index) => (
          <Process key={index} process={process} servers={servers} />
        ))}
      </ul>

      <h3>Also happened, probably unrelated</h3>
      {unrelated.length === 0 && <p className="muted">No other app went online.</p>}
      <ul>
        {unrelated.map(({ title, path, servers: contacted }) => (
          <li key={`${title} ${path}`}>
            {title}: <span className="muted">{contacted.join(", ")}</span>
          </li>
        ))}
      </ul>
      <Export key={id} source={source} id={id} />
    </article>
  );
}

function Server({ server, processes }: { server: RecordedServer; processes: RecordedProcess[] }) {
  const { name, domain, domainSource, ips, ports, owners, countries, homeNetwork, isNew, note } = server;
  const facts = [
    homeNetwork ? "your own network" : undefined,
    ...owners,
    ...countries.map((country) => `${country} (approximate)`),
    `port ${ports.join(", ")}`,
  ];
  const by = server.processes.map((index) => processes[index]?.title);
  return (
    <li className={isNew ? "serious" : undefined}>
      <div>
        <h2>
          {name}
          {isNew && <span className="badge">New</span>}
        </h2>
        {domainSource === "likely" && <p>Likely {domain}, but Mukhbir can't be sure.</p>}
        {note && <p>{note}</p>}
        <p className="muted">{facts.filter(Boolean).join(" · ")}</p>
        {domainSource === "dns" && <p className="address muted">{ips.join(" ")}</p>}
        <p>Contacted by {[...new Set(by)].join(", ")}</p>
      </div>
    </li>
  );
}

/** Deeper programs move right, but never off the screen. */
const MAX_INDENT = 12;

function Process({ process, servers }: { process: RecordedProcess; servers: RecordedServer[] }) {
  const { depth, title, path, scriptPath, parentDiffers, onlyLookedUp } = process;
  const contacted = process.servers.map((index) => servers[index]).filter((server) => server !== undefined);
  return (
    <li style={{ marginLeft: `${Math.min(depth, MAX_INDENT) * 18}px` }} title={scriptPath ?? path ?? undefined}>
      {title}
      {contacted.length > 0 && <strong> → {contacted.map(({ name }) => name).join(", ")}</strong>}
      {parentDiffers && <span className="muted"> It named another program as the one that started it.</span>}
      {onlyLookedUp.length > 0 && (
        <span className="muted"> Looked up {onlyLookedUp.join(", ")}, without a connection we saw.</span>
      )}
    </li>
  );
}

function Export({ source, id }: { source: Source; id: number }) {
  const [text, setText] = useState<string>();
  const [result, setResult] = useState<string>();
  const show = () =>
    source.recordingText(id).then(setText, (error: unknown) => setResult(`Couldn't prepare it: ${String(error)}.`));
  const save = () =>
    source.exportRecording(id).then(
      (path) => setResult(`Saved as ${path}`),
      (error: unknown) => setResult(`Couldn't save it: ${String(error)}.`),
    );
  return (
    <section>
      <h3>Share it</h3>
      {text === undefined ? (
        <button type="button" onClick={() => void show()}>
          Show what would be saved
        </button>
      ) : (
        <>
          <p>
            This is exactly what the file will hold. Your home folder is written as ~, and your other apps are left out.
            Read it before you share it.
          </p>
          <pre>{text}</pre>
          <button type="button" onClick={() => void save()}>
            Save in Downloads
          </button>
        </>
      )}
      {result && <p role="status">{result}</p>}
    </section>
  );
}
