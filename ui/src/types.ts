// These match the Rust types in crates/mukhbir-core/src/connection.rs.

export type TcpState =
  | "listen"
  | "synSent"
  | "synReceived"
  | "established"
  | "finWait1"
  | "finWait2"
  | "closeWait"
  | "closing"
  | "lastAck"
  | "timeWait"
  | "closed"
  | "unknown";

export interface ConnectionRow {
  id: string;
  /** null when the process ended before its name could be read. */
  appName: string | null;
  pid: number;
  remoteIp: string;
  remotePort: number;
  state: TcpState;
}
