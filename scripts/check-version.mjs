// The version is written in two files, and a release has it in its tag too. They have to agree.
//
//   node scripts/check-version.mjs           compares the files
//   node scripts/check-version.mjs v1.2.3    compares them with a tag too
import { readFileSync } from "node:fs";
import path from "node:path";

/** Answers with the version, or throws. */
export function agreedVersion(cargoToml, packageJson, tag) {
  const cargo = /^\[workspace\.package\]\r?\n(?:(?!\[).*\r?\n)*?version = "([^"]+)"/m.exec(cargoToml)?.[1];
  const { version } = JSON.parse(packageJson);
  if (!cargo || cargo !== version) throw new Error(`Cargo.toml says ${cargo}, and package.json says ${version}`);
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`${version} isn't a version like 1.2.3`);
  if (tag !== undefined && tag !== `v${version}`) throw new Error(`the tag is ${tag}, but the version is ${version}`);
  return version;
}

if (import.meta.main === undefined) throw new Error("This script needs Node.js 26 or newer.");
if (import.meta.main) {
  const read = (name) => readFileSync(path.join(import.meta.dirname, "..", name), "utf8");
  console.log(agreedVersion(read("Cargo.toml"), read("package.json"), process.argv[2]));
}
