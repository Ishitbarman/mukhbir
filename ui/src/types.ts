// These match the Rust types in crates/mukhbir-core/src and src-tauri/src/monitor.rs.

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

export type ScriptStatus = "notAHost" | "identified" | "notIdentified" | "needsAdmin";

export interface ConnectionRow {
  id: string;
  /** The most helpful short name, such as "node: vite". */
  title: string;
  /** null when the process ended before its name could be read. */
  appName: string | null;
  /** null when Windows hides it from apps without admin rights. */
  appPath: string | null;
  pid: number;
  services: string[];
  scriptStatus: ScriptStatus;
  scriptPath: string | null;
  scriptPackage: string | null;
  remoteIp: string;
  remotePort: number;
  homeNetwork: boolean;
  countryCode: string | null;
  country: string | null;
  owner: string | null;
  asn: number | null;
  domain: string | null;
  domainSource: string | null;
  /** Only in the live list. */
  state: TcpState | null;
  /** Only in the history, in milliseconds since 1970. */
  started: number | null;
  ended: number | null;
}

export interface ListenerRow {
  id: string;
  title: string;
  appPath: string | null;
  pid: number;
  port: number;
}

export interface LiveView {
  connections: ConnectionRow[];
  listeners: ListenerRow[];
  hasLocations: boolean;
  historyProblem: string | null;
  /** Alerts that nobody has dismissed yet. */
  alertCount: number;
  /** Blocks that need attention, such as one that isn't working. */
  blockProblems: number;
  /** Goes up when someone clicks a notification. */
  alertsWanted: number;
}

export interface HistoryPage {
  rows: ConnectionRow[];
  /** True when older matches were left out. */
  more: boolean;
}

export interface Settings {
  /** Two-letter code of the country the user picked. */
  home: string | null;
  flatMap: boolean;
  /** null follows the Windows setting. */
  reduceMotion: boolean | null;
}

export interface AlertRow {
  id: number;
  kind:
    | "newApp"
    | "newScript"
    | "unidentifiedScript"
    | "publisherChanged"
    | "signatureLost"
    | "signatureInvalid"
    | "nowSigned";
  title: string;
  text: string;
  appId: number | null;
  path: string | null;
  muted: boolean;
  created: number;
}

export interface KnownApp {
  id: number;
  name: string;
  path: string | null;
  signature: "signed" | "unsigned" | "invalid" | "notChecked";
  publisher: string | null;
  /** The newest attempt to read the file failed. */
  checkFailed: boolean;
  scripts: string[];
  muted: boolean;
  /** It was already here when alerts began. */
  baseline: boolean;
  firstSeen: number | null;
}

export interface Alerts {
  alerts: AlertRow[];
  known: KnownApp[];
}

/** A Windows Firewall rule, in words. */
export interface FirewallRule {
  name: string;
  group: string;
  description: string;
  program: string;
  direction: string;
  action: string;
  profiles: string;
  protocol: string;
  enabled: boolean;
  /** Empty unless something changed the rule. */
  limits: string;
}

export interface BlockPreview {
  id: string;
  app: string;
  rule: FirewallRule;
  warnings: string[];
  /** False when this copy isn't installed. */
  canChange: boolean;
}

export interface BlockedApp {
  id: string;
  app: string;
  rule: FirewallRule;
  since: number | null;
  /** When it went online although it was blocked. */
  failed: number | null;
  status: string;
  isProblem: boolean;
}

export interface BlockedApps {
  apps: BlockedApp[];
  canChange: boolean;
}
