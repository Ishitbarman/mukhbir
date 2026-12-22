import type { ListenerRow } from "./types";

export function UdpTable({ rows, search }: { rows: ListenerRow[]; search: string }) {
  const wanted = search.trim().toLowerCase();
  const shown = rows.filter((row) =>
    [row.title, row.appPath, row.pid, row.port].join("\n").toLowerCase().includes(wanted),
  );
  return (
    <>
      <p className="notice">
        These apps can use UDP. Windows doesn't say who they talk to without admin rights, so the destination isn't
        visible here, and UDP isn't saved to the history.
      </p>
      <table>
        <thead>
          <tr>
            <th scope="col">App</th>
            <th scope="col" className="number">
              Process ID
            </th>
            <th scope="col" className="number">
              Port on this computer
            </th>
          </tr>
        </thead>
        <tbody>
          {shown.map((row) => (
            <tr key={row.id}>
              <td className="app" title={row.appPath ?? undefined}>
                {row.title}
              </td>
              <td className="number">{row.pid}</td>
              <td className="number">{row.port}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  );
}
