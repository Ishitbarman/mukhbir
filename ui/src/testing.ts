// Made-up data that several tests share.
import type { ConnectionRow } from "./types";

export function row(changes: Partial<ConnectionRow> = {}): ConnectionRow {
  return {
    id: "1",
    title: "demo.exe",
    appName: "demo.exe",
    appPath: "C:\\Demo\\demo.exe",
    pid: 42,
    services: [],
    scriptStatus: "notAHost",
    scriptPath: null,
    scriptPackage: null,
    remoteIp: "203.0.113.5",
    remotePort: 443,
    homeNetwork: false,
    countryCode: "XE",
    country: "Exampleland",
    owner: "Example Networks",
    asn: 65000,
    domain: null,
    domainSource: null,
    state: "established",
    started: null,
    ended: null,
    ...changes,
  };
}
