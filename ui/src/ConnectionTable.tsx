import type { ConnectionRow } from "./types";

export function ConnectionTable({ rows }: { rows: ConnectionRow[] }) {
  return (
    <table>
      <thead>
        <tr>
          <th scope="col">App</th>
          <th scope="col" className="number">
            Process ID
          </th>
          <th scope="col">IP address</th>
          <th scope="col" className="number">
            Port
          </th>
          <th scope="col">State</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.id}>
            <td className="app" title={row.appName ?? undefined}>
              {row.appName ?? <span className="muted">Process has ended</span>}
            </td>
            <td className="number">{row.pid}</td>
            <td className="address">{row.remoteIp}</td>
            <td className="number">{row.remotePort}</td>
            <td>{row.state}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
