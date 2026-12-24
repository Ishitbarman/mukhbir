// Collects the licence texts of everything that is built into Mukhbir. Most of these licences ask
// for their text to travel with the program, so the installer includes the result.
//
//   node scripts/make-licences.mjs    writes data/licences.txt
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";

const ROOT = path.join(import.meta.dirname, "..");
const TARGET = "x86_64-pc-windows-msvc";
const SHIPPED = ["mukhbir", "mukhbir-helper"];
// These packages forgot to include their text. The files hold it, from each project's own repo.
const MISSING = {
  "alloc-stdlib": "alloc-stdlib",
  selectors: "MPL-2.0",
  "webview2-com": "webview2-com",
  "webview2-com-macros": "webview2-com",
  "webview2-com-sys": "webview2-com",
};
const NAMES = /^(licen[cs]e|copying|notice|copyright|unlicense)/i;

/** The IDs of every package that ends up in the programs. Tools used only to build are left out. */
export function builtIn({ packages, resolve }) {
  const nodes = new Map(resolve.nodes.map((node) => [node.id, node]));
  const waiting = packages.filter(({ name, source }) => source === null && SHIPPED.includes(name)).map(({ id }) => id);
  const found = new Set();
  while (waiting.length > 0) {
    const id = waiting.pop();
    if (found.has(id)) continue;
    found.add(id);
    const normal = nodes.get(id).deps.filter(({ dep_kinds }) => dep_kinds.some(({ kind }) => kind === null));
    waiting.push(...normal.map(({ pkg }) => pkg));
  }
  return found;
}

/** One entry for each different text, with everything that uses it. */
export function grouped(entries) {
  const texts = new Map();
  for (const { name, text } of entries) {
    const plain = text.replaceAll("\r\n", "\n").trim();
    texts.set(plain, [...(texts.get(plain) ?? []), name]);
  }
  return [...texts].map(([text, names]) => ({ text, names: [...new Set(names)].sort() }));
}

function licenceTexts(name, folder) {
  const files = readdirSync(folder, { withFileTypes: true }).filter((file) => file.isFile() && NAMES.test(file.name));
  const paths = files.map((file) => path.join(folder, file.name));
  const extra = MISSING[name.split(" ")[0]];
  if (paths.length === 0 && extra) paths.push(path.join(import.meta.dirname, "licences", `${extra}.txt`));
  if (paths.length === 0) throw new Error(`${name} comes without a licence text. Add it to scripts/licences.`);
  return paths.map((file) => readFileSync(file, "utf8"));
}

function rustPackages() {
  const args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET];
  const metadata = JSON.parse(execFileSync("cargo", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 1 << 28 }));
  const wanted = builtIn(metadata);
  return metadata.packages
    .filter(({ id, source }) => wanted.has(id) && source !== null)
    .map(({ name, version, license, repository, manifest_path }) => ({
      name: `${name} ${version}`,
      licence: license,
      source: repository ?? `https://crates.io/crates/${name}`,
      folder: path.dirname(manifest_path),
    }));
}

function npmPackages() {
  const { packages } = JSON.parse(readFileSync(path.join(ROOT, "package-lock.json"), "utf8"));
  return Object.entries(packages)
    .filter(([place, info]) => place !== "" && !info.dev && !info.optional)
    .map(([place, { version, license }]) => {
      const name = place.replace(/^.*node_modules\//, "");
      const source = `https://www.npmjs.com/package/${name}`;
      return { name: `${name} ${version}`, licence: license, source, folder: path.join(ROOT, place) };
    });
}

if (import.meta.main === undefined) throw new Error("This script needs Node.js 26 or newer.");
if (import.meta.main) {
  const all = [...rustPackages(), ...npmPackages()];
  const line = "=".repeat(80);
  const list = all.map(({ name, licence, source }) => `${name}: ${licence}, ${source}`).sort();
  const texts = grouped(all.flatMap(({ name, folder }) => licenceTexts(name, folder).map((text) => ({ name, text }))));
  const parts = [
    "Mukhbir is built with the software below, and with the Rust standard library (MIT or Apache-2.0).",
    "Thank you to everyone who made it. The addresses lead to the source code.",
    list.join("\n"),
    ...texts.map(({ names, text }) => `${line}\n${names.join(", ")}\n${line}\n\n${text}`),
  ];
  writeFileSync(path.join(ROOT, "data", "licences.txt"), `${parts.join("\n\n")}\n`);
  console.log(`Collected ${texts.length} licence texts of ${all.length} packages.`);
}
