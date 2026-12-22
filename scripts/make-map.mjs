// Makes ui/src/globe/map.json from Natural Earth (https://www.naturalearthdata.com, public domain).
//
//   node scripts/make-map.mjs
//
// The result is stored in the repo, so building Mukhbir never needs this script or the internet.
import { writeFileSync } from "node:fs";
import path from "node:path";
import { sha256 } from "./fetch-data.mjs";

const SOURCE = "https://raw.githubusercontent.com/nvkelso/natural-earth-vector/v5.1.2/geojson/";
const LAND = ["ne_50m_land", "e874b27a51d146452be360cafb3cc50c86001074a67d534113e6534682f9826b"];
// The second one adds places such as Réunion, which the first counts as part of France.
const COUNTRIES = [
  ["ne_10m_admin_0_countries", "239eec57ac17f100a11e2536cffc56752c318b50ae765b0918ff7aab4ce8f255"],
  ["ne_10m_admin_0_map_units", "57da82be755f4afccd8f3b14251bb2752f5df1395f47d2d86f817470c4a48862"],
];
const TARGET = path.join(import.meta.dirname, "..", "ui", "src", "globe", "map.json");
/** Degrees between two dots. */
const STEP = 1.5;

const rounded = (number) => Math.round(number * 10) / 10;

/** Whether a point is on land. Each ring is a list of [longitude, latitude]. */
export function isInside(longitude, latitude, rings) {
  let inside = false;
  for (const ring of rings) {
    for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
      const [x1, y1] = ring[i];
      const [x2, y2] = ring[j];
      const crosses = y1 > latitude !== y2 > latitude;
      if (crosses && longitude < ((x2 - x1) * (latitude - y1)) / (y2 - y1) + x1) inside = !inside;
    }
  }
  return inside;
}

/** Dots on land, as rows of [latitude, longitude, longitude, ...], evenly spread on a globe. */
export function landDots(rings, step) {
  const rows = [];
  for (let latitude = -90 + step / 2; latitude < 90; latitude += step) {
    const amount = Math.max(1, Math.round((360 * Math.cos((latitude * Math.PI) / 180)) / step));
    const row = [rounded(latitude)];
    for (let index = 0; index < amount; index++) {
      const longitude = -180 + ((index + 0.5) * 360) / amount;
      if (isInside(longitude, latitude, rings)) row.push(rounded(longitude));
    }
    if (row.length > 1) rows.push(row);
  }
  return rows;
}

/** Where to put each country's label: two-letter code to [longitude, latitude]. */
export function places(features) {
  const found = {};
  for (const { properties } of features) {
    // "_EH" also has codes that Natural Earth leaves out of the plain field for some countries.
    for (const code of [properties.ISO_A2, properties.ISO_A2_EH]) {
      // XD isn't a country. Natural Earth uses it for one disputed area.
      if (!/^[A-Z]{2}$/.test(code) || code === "XD") continue;
      found[code] ??= [rounded(properties.LABEL_X), rounded(properties.LABEL_Y)];
    }
  }
  return Object.fromEntries(Object.entries(found).sort(([a], [b]) => (a < b ? -1 : 1)));
}

async function download([name, checksum]) {
  const response = await fetch(`${SOURCE}${name}.geojson`, { signal: AbortSignal.timeout(120_000) });
  if (!response.ok) throw new Error(`${name}: the server answered ${response.status}`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (sha256(bytes) !== checksum) throw new Error(`${name} doesn't match its checksum`);
  return JSON.parse(bytes.toString("utf8")).features;
}

if (import.meta.main === undefined) throw new Error("This script needs Node.js 26 or newer.");
if (import.meta.main) {
  const [land, ...countries] = await Promise.all([LAND, ...COUNTRIES].map(download));
  const rings = land.flatMap(({ geometry }) =>
    geometry.type === "Polygon" ? geometry.coordinates : geometry.coordinates.flat(),
  );
  const map = { land: landDots(rings, STEP), places: places(countries.flat()) };
  writeFileSync(TARGET, `${JSON.stringify(map).replaceAll("],", "],\n")}\n`);
  const dots = map.land.reduce((sum, row) => sum + row.length - 1, 0);
  console.log(`Saved ${dots} dots and ${Object.keys(map.places).length} places.`);
}
