// Fails if an npm package has a licence we haven't agreed to ship or build with.
import { readFileSync } from "node:fs";

const ALLOWED = new Set([
  "0BSD",
  "Apache-2.0",
  "BlueOak-1.0.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "CC0-1.0",
  "ISC",
  "MIT",
  "MIT-0",
  "Python-2.0",
]);
// Used only while building, and never shipped inside the app.
const ALLOWED_FOR_BUILDING = new Set(["CC-BY-4.0", "MPL-2.0"]);

/** Understands "MIT", "(MIT OR GPL-3.0)" and "MIT AND ISC". Anything else fails. */
export function isAllowed(licence, allowed) {
  const plain = String(licence ?? "").replace(/^\(([^()]*)\)$/, "$1");
  const isListed = (part) => allowed.has(part);
  if (!plain.includes(" AND ")) return plain.split(" OR ").some(isListed);
  // A mix of AND, OR and brackets never matches a listed name, so it fails.
  return plain.split(" AND ").every(isListed);
}

if (import.meta.main === undefined) throw new Error("This script needs Node.js 26 or newer.");
if (import.meta.main) {
  const { packages } = JSON.parse(readFileSync("package-lock.json", "utf8"));
  const entries = Object.entries(packages).filter(([name]) => name !== "");
  const problems = entries.filter(([, info]) => {
    const allowed = info.dev ? new Set([...ALLOWED, ...ALLOWED_FOR_BUILDING]) : ALLOWED;
    return !isAllowed(info.license, allowed);
  });

  for (const [name, info] of problems) console.error(`${name}: ${info.license ?? "no licence given"}`);
  console.log(`Checked ${entries.length} npm packages, ${problems.length} with a licence problem.`);
  process.exitCode = problems.length > 0 ? 1 : 0;
}
