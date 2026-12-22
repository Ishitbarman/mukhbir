import { BlockPanel } from "./BlockPanel";
import { countryLabel, stateLabel, timeLabel } from "./rows";
import type { Source } from "./source";
import type { ConnectionRow } from "./types";

interface Props {
  source: Source;
  row: ConnectionRow;
  /** The connection was in the live list, and isn't any more. */
  hasClosed: boolean;
  onShowBlocked: () => void;
  onClose: () => void;
}

/** Everything we know about one connection, and why some of it is missing. */
export function Details({ source, row, hasClosed, onShowBlocked, onClose }: Props) {
  const facts: [string, string][] = [
    ["Program", row.appPath ?? hiddenPath(row)],
    ["Process ID", String(row.pid)],
  ];
  if (row.services.length > 0) facts.push(["Windows services", row.services.join(", ")]);
  if (row.scriptStatus !== "notAHost") facts.push(["Script", script(row)]);
  if (row.scriptPackage) facts.push(["Package", row.scriptPackage]);
  facts.push(
    ["Address", `${row.remoteIp}, port ${row.remotePort}`],
    ["Website", row.domain ?? "Unknown. Seeing website names needs admin rights, and Mukhbir can't do it yet."],
    ["Country", row.homeNetwork || !row.country ? countryLabel(row) : `${row.country} (approximate)`],
  );
  if (row.owner) facts.push(["Network owner", row.asn ? `${row.owner} (AS${row.asn})` : row.owner]);
  if (row.state) facts.push(["State", hasClosed ? "Closed" : stateLabel(row.state)]);
  if (row.started) facts.push(["Started", timeLabel(row.started)]);
  if (row.started) facts.push(["Ended", row.ended ? timeLabel(row.ended) : "Still open"]);

  return (
    <aside aria-label="Connection details">
      <div className="title">
        <h2>{row.title}</h2>
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
      <dl>
        {facts.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      {row.appPath && <BlockPanel key={row.id} source={source} rowId={row.id} onShowBlocked={onShowBlocked} />}
    </aside>
  );
}

function hiddenPath(row: ConnectionRow): string {
  return row.appName
    ? `${row.appName}. Windows shows the full path only to admins.`
    : "Unknown. The process ended before Mukhbir could look at it.";
}

function script(row: ConnectionRow): string {
  if (row.scriptPath) return row.scriptPath;
  return row.scriptStatus === "needsAdmin"
    ? "Windows shows it only to admins."
    : "Not identified. The code may have been typed in, or the command wasn't clear.";
}
