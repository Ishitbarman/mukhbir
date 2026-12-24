import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { agreedVersion } from "./check-version.mjs";

const cargo = (version) => `[workspace]\nversion = "9.9.9"\n\n[workspace.package]\nedition = "2024"\nversion = "${version}"\n`;
const npm = (version) => JSON.stringify({ version });

test("the files in this repo agree", () => {
  assert.ok(agreedVersion(readFileSync("Cargo.toml", "utf8"), readFileSync("package.json", "utf8")));
});

test("every difference is an error", () => {
  assert.equal(agreedVersion(cargo("1.2.3"), npm("1.2.3"), "v1.2.3"), "1.2.3");
  assert.throws(() => agreedVersion(cargo("1.2.3"), npm("1.2.4")), /Cargo.toml says 1.2.3/);
  assert.throws(() => agreedVersion(cargo("1.2.3"), npm("1.2.3"), "v1.2.4"), /the tag is v1.2.4/);
  assert.throws(() => agreedVersion(cargo("1.2.3"), npm("1.2.3"), "1.2.3"), /the tag is/);
  assert.throws(() => agreedVersion(cargo("1.2"), npm("1.2")), /like 1.2.3/);
  assert.throws(() => agreedVersion("", npm("1.2.3")), /undefined/);
});
