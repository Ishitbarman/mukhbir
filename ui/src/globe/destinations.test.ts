import { expect, test } from "vitest";
import { row } from "../testing";
import { overview } from "./destinations";
import { COUNTRIES, placeOf } from "./places";

const to = (id: string, countryCode: string | null, country: string | null) => row({ id, countryCode, country });

test("one line per country, with the busiest first", () => {
  const { destinations } = overview([to("1", "JP", "Japan"), to("2", "BR", "Brazil"), to("3", "BR", "Brazil")]);
  expect(destinations.map(({ name, rows }) => [name, rows.length])).toEqual([["Brazil", 2], ["Japan", 1]]);
});

test("never guesses a place", () => {
  // XE isn't a real country, so it isn't on the map.
  const rows = [to("1", null, null), to("2", "XE", "Exampleland"), to("3", "constructor", "x")];
  const { destinations, unknown } = overview(rows);
  expect(destinations).toEqual([]);
  expect(unknown).toEqual(rows);
});

test("counts every connection exactly once", () => {
  const rows = [
    to("1", "JP", "Japan"),
    to("2", "JP", "Japan"),
    to("3", null, null),
    row({ id: "4", homeNetwork: true, countryCode: null }),
    row({ id: "5", homeNetwork: true, countryCode: "JP" }),
  ];
  const { destinations, unknown, homeNetwork } = overview(rows);
  const all = [...destinations.flatMap((destination) => destination.rows), ...unknown, ...homeNetwork];
  expect(all.map(({ id }) => id).sort()).toEqual(["1", "2", "3", "4", "5"]);
});

test("a line stays for a moment after its last connection closes", () => {
  const closed = [to("9", "JP", "Japan"), to("8", null, null), to("7", "BR", "Brazil")];
  const { destinations, unknown } = overview([to("1", "BR", "Brazil")], closed);
  expect(destinations.map(({ name, rows }) => [name, rows.length])).toEqual([["Brazil", 1], ["Japan", 0]]);
  expect(unknown).toEqual([]);
});

test("small and separate places are on the map too", () => {
  for (const code of ["IN", "US", "SG", "HK", "MT", "RE", "GF", "TW", "XK"]) expect(placeOf(code)).toBeDefined();
  expect(COUNTRIES.length).toBe(250);
  expect(COUNTRIES.every(({ code, name }) => name !== code)).toBe(true);
});
