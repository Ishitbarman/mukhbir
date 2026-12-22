// How the globe looks and moves. These are safe to play with: save, and the app updates.
// A colour can be a code like "#ffb454" or a name like "orange".

export const COLOURS = {
  land: "#5f8391",
  sea: "#0f1b22",
  seaEdge: "#0a1116",
  /** The thin light around the globe. */
  air: "#3f8ea3",
  home: "#ffb454",
  /** Lines start in the home colour and end in this one. */
  away: "#58d3c4",
};

/** How long a line stays after its last connection closes, while it fades. */
export const LINE_STAYS_MS = 4000;
/** How long a light takes to travel along a line. */
export const TRAVEL_MS = 1500;
/** How often a light travels along each line when nothing new happens. */
export const EVERY_MS = 6000;
/** Enough to look smooth, and half the work of 60. Turning the globe always uses the full speed. */
export const FRAMES_PER_SECOND = 30;
