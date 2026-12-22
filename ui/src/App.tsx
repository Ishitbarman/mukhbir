import { ConnectionTable } from "./ConnectionTable";
import type { ConnectionRow } from "./types";
import { useConnections } from "./useConnections";

export function App() {
  const connections = useConnections();

  return (
    <>
      <header>
        <h1>Mukhbir</h1>
        {connections.status === "ready" && <p>{summary(connections.rows)}</p>}
      </header>
      <main>
        {connections.status === "loading" && <p className="notice">Reading connections…</p>}
        {connections.status === "failed" && (
          <p className="notice" role="alert">
            Couldn't read connections: {connections.message}. Trying again every second.
          </p>
        )}
        {connections.status === "ready" &&
          (connections.rows.length > 0 ? (
            <ConnectionTable rows={connections.rows} />
          ) : (
            <p className="notice">No app has an open TCP connection right now.</p>
          ))}
      </main>
      <footer>
        TCP only for now. Connections shorter than a second can be missed, and UDP, which many browsers use, isn't
        shown.
      </footer>
    </>
  );
}

function summary(rows: ConnectionRow[]): string {
  // Two copies of the same program count as one app.
  const apps = new Set(rows.map((row) => row.appName ?? `process ${row.pid}`)).size;
  const count = (amount: number, word: string) => `${amount} ${word}${amount === 1 ? "" : "s"}`;
  return `${count(apps, "app")} online, ${count(rows.length, "connection")}`;
}
