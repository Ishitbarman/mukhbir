// Downloads the offline location files from DB-IP (https://db-ip.com, CC BY 4.0).
//
//   node scripts/fetch-data.mjs            get the pinned version, if it isn't here yet
//   node scripts/fetch-data.mjs --optional the same, but a failure is only a warning
//   node scripts/fetch-data.mjs --update   pin and download the newest version
//
// DB-IP keeps only the last few months online. If the pinned month is gone, run --update
// and commit the change to data/versions.json.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import path from "node:path";
import { gunzipSync } from "node:zlib";

const FOLDER = path.join(import.meta.dirname, "..", "data");
const PINS = path.join(FOLDER, "versions.json");
const FILES = { "dbip-country.mmdb": "dbip-country-lite", "dbip-asn.mmdb": "dbip-asn-lite" };

export const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");

/** The current month and the one before it, as "2026-01". A new file can be a little late. */
export function recentMonths(now) {
  return [0, 1].map((back) => new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - back, 1)).toISOString().slice(0, 7));
}

/** Only a real month can end up in the address, whatever is in versions.json. */
export function address(source, month) {
  const parts = /^(\d{4})-(0[1-9]|1[0-2])$/.exec(month);
  if (!parts) throw new Error("the month in versions.json isn't valid");
  return `https://download.db-ip.com/free/${source}-${Number(parts[1])}-${parts[2]}.mmdb.gz`;
}

async function download(source, month) {
  const response = await fetch(address(source, month), {
    signal: AbortSignal.timeout(120_000),
  });
  if (!response.ok) throw new Error(`DB-IP answered ${response.status} for ${source} ${month}`);
  return gunzipSync(Buffer.from(await response.arrayBuffer()));
}

// Writes to a temporary name first, so an interrupted run can't leave half a file.
function save(name, bytes) {
  const target = path.join(FOLDER, name);
  writeFileSync(`${target}.part`, bytes);
  renameSync(`${target}.part`, target);
}

async function fetchPinned() {
  const pins = JSON.parse(readFileSync(PINS, "utf8"));
  await Promise.all(
    Object.entries(FILES).map(async ([name, source]) => {
      const target = path.join(FOLDER, name);
      if (existsSync(target) && sha256(readFileSync(target)) === pins.sha256[name]) return;
      const bytes = await download(source, pins.month);
      if (sha256(bytes) !== pins.sha256[name]) throw new Error(`${name} doesn't match its pinned checksum`);
      save(name, bytes);
    }),
  );
  console.log(`Location data ${pins.month} is ready.`);
}

async function update() {
  let problem;
  for (const month of recentMonths(new Date())) {
    try {
      const names = Object.keys(FILES);
      const contents = await Promise.all(names.map((name) => download(FILES[name], month)));
      names.forEach((name, index) => save(name, contents[index]));
      const checksums = Object.fromEntries(names.map((name, index) => [name, sha256(contents[index])]));
      save("versions.json", `${JSON.stringify({ month, sha256: checksums }, null, 2)}\n`);
      console.log(`Pinned location data ${month}.`);
      return;
    } catch (error) {
      problem = error;
    }
  }
  throw problem;
}

if (import.meta.main === undefined) throw new Error("This script needs Node.js 26 or newer.");
if (import.meta.main) {
  const mode = process.argv[2];
  try {
    await (mode === "--update" ? update() : fetchPinned());
  } catch (error) {
    console.error(`Location data: ${error.message}. If the month is no longer online, run "npm run data -- --update".`);
    // Mukhbir works without these files. It just can't show countries and network owners.
    process.exitCode = mode === "--optional" ? 0 : 1;
  }
}
