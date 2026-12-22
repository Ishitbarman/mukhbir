// The map: dots on land, and one point per country. scripts/make-map.mjs makes the file.
import map from "./map.json";

/** Longitude and latitude, in degrees. */
export type Place = readonly [longitude: number, latitude: number];

/** Rows of [latitude, longitude, longitude, ...]. */
export const LAND: number[][] = map.land;

const PLACES = new Map(Object.entries(map.places as Record<string, number[]>));
const NAMES = new Intl.DisplayNames(["en"], { type: "region" });

/** undefined when the code isn't on the map. We never guess a place. */
export function placeOf(code: string | null): Place | undefined {
  const found = code === null ? undefined : PLACES.get(code);
  return found && [found[0], found[1]];
}

export const countryName = (code: string) => NAMES.of(code) ?? code;

/** Every country that can be picked as home, from A to Z. */
export const COUNTRIES = [...PLACES.keys()]
  .map((code) => ({ code, name: countryName(code) }))
  .sort((a, b) => a.name.localeCompare(b.name));
