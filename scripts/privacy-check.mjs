// Stops private details from one computer ending up in the public repo.
//
//   node scripts/privacy-check.mjs --all              every tracked file (used in CI)
//   node scripts/privacy-check.mjs --staged           what is about to be committed
//   node scripts/privacy-check.mjs --history <range>  every commit in a range
//   node scripts/privacy-check.mjs --text <file>      a commit message or PR text
//
// It never prints the text it matched, because CI logs are public too.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { BlockList, isIP } from "node:net";
import os from "node:os";

const WORDS_FILE = ".privacy-words.local";
const FORBIDDEN_FILES = /\.(db|sqlite3?|etl|pcap(ng)?|mmdb|log|gif|jpe?g|webp|mp4)$/i;
const IMAGE = /\.(png|ico|icns)$/i;
const IMAGE_HOME = "src-tauri/icons/";
const DEMO = "docs/demo.gif"; // Made by scripts/record-demo.mjs, which only sees demo mode.
const LOCKFILE = /(^|\/)(Cargo\.lock|package-lock\.json)$/;

// Only addresses that can't belong to a real person or server.
const allowed = new BlockList();
allowed.addSubnet("192.0.2.0", 24, "ipv4");
allowed.addSubnet("198.51.100.0", 24, "ipv4");
allowed.addSubnet("203.0.113.0", 24, "ipv4");
allowed.addSubnet("127.0.0.0", 8, "ipv4");
allowed.addAddress("0.0.0.0", "ipv4");
allowed.addSubnet("2001:db8::", 32, "ipv6");
allowed.addAddress("::1", "ipv6");
allowed.addAddress("::", "ipv6");

function isAllowedAddress(text) {
  const mapped = /^::ffff:(\d+\.\d+\.\d+\.\d+)$/i.exec(text);
  const address = mapped ? mapped[1] : text;
  return allowed.check(address, isIP(address) === 6 ? "ipv6" : "ipv4");
}

function hasRealAddress(line) {
  const v4 = line.match(/(?<![\d.])\d{1,3}(?:\.\d{1,3}){3}(?![\d.]*\d)/g) ?? [];
  const v6 = line.match(/(?<![\w:])[0-9a-f:]*:[0-9a-f:]*:[0-9a-f:.]*(?![\w:])/gi) ?? [];
  return [...v4, ...v6]
    .map((candidate) => candidate.replace(/\.$/, ""))
    .some((candidate) => isIP(candidate) !== 0 && !isAllowedAddress(candidate));
}

/** Returns a list of { line, problem }. Never includes the matched text. */
export function scanText(text, { words = [], allow = [], addresses = true } = {}) {
  const problems = [];
  text.split(/\r?\n/).forEach((original, index) => {
    let line = original.toLowerCase();
    for (const publicWord of allow) line = line.replaceAll(publicWord.toLowerCase(), "");
    const add = (problem) => problems.push({ line: index + 1, problem });

    if (words.some((word) => line.includes(word.toLowerCase()))) add("private word");
    if (/[a-z]:[\\/]+users[\\/]+(?!example\b|public\b)[^\\/\s"'<>|]+/i.test(line)) add("home folder path");
    if (addresses && hasRealAddress(original)) add("IP address outside the documentation ranges");
  });
  return problems;
}

export function scanFileName(name) {
  if (name === DEMO) return null;
  if (FORBIDDEN_FILES.test(name)) return "file type that can hold private data";
  if (IMAGE.test(name) && !name.startsWith(IMAGE_HOME)) return "image outside the icons folder";
  return null;
}

/** Words that identify this computer, plus the ones listed in the ignored file. */
export function loadPrivateWords() {
  const words = [os.userInfo().username, os.hostname()];
  const allow = [];
  if (existsSync(WORDS_FILE)) {
    for (const raw of readFileSync(WORDS_FILE, "utf8").split(/\r?\n/)) {
      const line = raw.trim();
      if (line === "" || line.startsWith("#")) continue;
      if (line.startsWith("allow:")) allow.push(line.slice(6).trim());
      else words.push(line);
    }
  } else if (!process.env.CI) {
    throw new Error(`${WORDS_FILE} is missing. Create it so your private words can be checked.`);
  }
  // On CI the "computer" is a throwaway machine with a generic name.
  return { words: process.env.CI ? [] : words.filter((word) => word.length >= 3), allow };
}

const git = (...args) => execFileSync("git", args, { encoding: "utf8", maxBuffer: 1 << 28 });
const lines = (text) => text.split("\0").filter(Boolean);

function checkFile(name, read, options, report) {
  const nameProblem = scanFileName(name);
  if (nameProblem) report(name, nameProblem);
  for (const { problem } of scanText(name, { ...options, addresses: false })) report("a file name", problem);
  if (IMAGE.test(name) || name === DEMO) return;
  const addresses = !LOCKFILE.test(name); // Versions in lockfiles can look like addresses.
  for (const { line, problem } of scanText(read(), { ...options, addresses })) report(`${name}:${line}`, problem);
}

function run(mode, value) {
  const options = loadPrivateWords();
  const found = [];
  const report = (where, problem) => found.push(`${where}: ${problem}`);

  if (mode === "--all") {
    for (const name of lines(git("ls-files", "-z"))) checkFile(name, () => git("show", `:${name}`), options, report);
  } else if (mode === "--staged") {
    for (const name of lines(git("diff", "--cached", "--name-only", "--diff-filter=d", "-z"))) {
      checkFile(name, () => git("show", `:${name}`), options, report);
    }
  } else if (mode === "--text") {
    for (const { line, problem } of scanText(readFileSync(value, "utf8"), options)) report(`text:${line}`, problem);
  } else if (mode === "--history") {
    for (const commit of git("rev-list", ...value.split(" ")).split("\n").filter(Boolean)) {
      const short = commit.slice(0, 8);
      const [message, ...emails] = git("show", "-s", "--format=%B%x00%ae%x00%ce", commit).split("\0");
      for (const { problem } of scanText(message, options)) report(`${short} message`, problem);
      for (const email of emails.map((item) => item.trim())) {
        if (!/@users\.noreply\.github\.com$|^noreply@github\.com$/.test(email)) report(short, "real email address");
      }
      const changed = git("diff-tree", "-m", "--root", "--no-commit-id", "--name-only", "--diff-filter=d", "-r", "-z", commit);
      for (const name of lines(changed)) {
        checkFile(name, () => git("show", `${commit}:${name}`), options, (where, problem) => report(`${short} ${where}`, problem));
      }
    }
  } else {
    throw new Error("Use --all, --staged, --history <range> or --text <file>.");
  }

  if (found.length > 0) {
    console.error(`Privacy check FAILED (${found.length}):\n  ${found.join("\n  ")}`);
    process.exit(1);
  }
  console.log(`Privacy check passed (${mode.slice(2)}).`);
}

if (import.meta.main === undefined) throw new Error("This script needs Node.js 26 or newer.");
if (import.meta.main) {
  try {
    run(process.argv[2], process.argv[3]);
  } catch (error) {
    console.error(`Privacy check could not run: ${error.message}`);
    process.exit(2);
  }
}
