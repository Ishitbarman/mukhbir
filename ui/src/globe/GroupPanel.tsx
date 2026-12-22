import { count } from "../rows";
import type { ConnectionRow } from "../types";

interface Props {
  title: string;
  rows: ConnectionRow[];
  onSelect: (row: ConnectionRow) => void;
  onShowInList: () => void;
  onClose: () => void;
}

/** The connections behind one line. Picking one opens the same details as in the list. */
export function GroupPanel({ title, rows, onSelect, onShowInList, onClose }: Props) {
  return (
    <aside aria-label={title}>
      <div className="title">
        <h2>{title}</h2>
        <button type="button" onClick={onClose}>
          Close
        </button>
      </div>
      <p className="muted">
        {rows.length > 0 ? count(rows.length, "open connection") : "No open connections any more."}
      </p>
      <ul className="connections">
        {rows.map((row) => (
          <li key={row.id}>
            <button type="button" onClick={() => onSelect(row)}>
              <span>{row.title}</span>
              <span className="muted">{row.owner ?? row.remoteIp}</span>
            </button>
          </li>
        ))}
      </ul>
      {rows.length > 0 && (
        <button type="button" onClick={onShowInList}>
          Show in the list
        </button>
      )}
    </aside>
  );
}
