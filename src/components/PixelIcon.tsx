// 8×8 pixel glyphs from design/mockup.html ('#' = on).
import type { ResultItem } from "../lib/types";

const GLYPHS = {
  globe: ["..####..", ".#.##.#.", "#..##..#", "########", "#..##..#", "#..##..#", ".#.##.#.", "..####.."],
  box: ["..####..", ".#....#.", "########", "#..##..#", "#..##..#", "#......#", "#......#", "########"],
  file: ["#####...", "#...#...", "#...####", "#......#", "#.####.#", "#......#", "#.###..#", "########"],
  folder: ["........", "###.....", "#..#####", "#......#", "#......#", "#......#", "########", "........"],
  calc: ["########", "#......#", "#.####.#", "#......#", "#.#.#..#", "#......#", "#.#.#..#", "########"],
  search: [".####...", "#....#..", "#....#..", "#....#..", "#....#..", ".####...", ".....##.", "......##"],
  moon: ["..####..", ".#..###.", "#...####", "#...####", "#...####", "#...####", ".#..###.", "..####.."],
  dropper: [".....###", "....####", "...#.###", "..#.#.#.", ".#...#..", "#...#...", "#..#....", "###....."],
};

export type Glyph = keyof typeof GLYPHS;

export function PixelIcon({ glyph }: { glyph: Glyph }) {
  return (
    <svg viewBox="0 0 8 8" fill="currentColor" shapeRendering="crispEdges" aria-hidden="true">
      {GLYPHS[glyph].flatMap((row, y) =>
        [...row].map((c, x) => (c === "#" ? <rect key={`${x},${y}`} x={x} y={y} width="1" height="1" /> : null)),
      )}
    </svg>
  );
}

/** Category (colour), section heading and kind word for a row. */
export function describe(item: ResultItem): { cat: string; section: string; code: string; glyph: Glyph } {
  switch (item.kind) {
    case "app":
      return { cat: "app", section: "Applications", code: "App", glyph: "box" };
    case "calc":
      return { cat: "calc", section: "Calculator", code: "Calc", glyph: "calc" };
    case "system":
      return { cat: "sys", section: "Commands", code: "System", glyph: "moon" };
    case "web":
      return { cat: "web", section: "Web", code: "Web", glyph: "globe" };
    case "file": {
      const ext = /\.([a-z0-9]{1,4})$/i.exec(item.title)?.[1];
      return { cat: "file", section: "Files", code: ext?.toUpperCase() ?? "File", glyph: "file" };
    }
    case "folder":
      return { cat: "file", section: "Files", code: "Folder", glyph: "folder" };
    case "color":
      return { cat: "color", section: "Colour", code: "Colour", glyph: "dropper" };
    case "picker":
      return { cat: "color", section: "Commands", code: "Colour", glyph: "dropper" };
    case "scope":
      return { cat: "cmd", section: "Scopes", code: "Command", glyph: "search" };
  }
}

/** The real app icon if cached, otherwise a pixel glyph on a soft tile. */
export function ResultIcon({ item }: { item: ResultItem }) {
  const { cat, glyph } = describe(item);
  // A colour result shows its own colour.
  if (item.action.type === "showColor") {
    return <span className="kit-well kit-well--swatch" style={{ background: item.action.hex }} aria-hidden="true" />;
  }
  return (
    <span className={`kit-well c-${cat}`} aria-hidden="true">
      {item.icon ? <img src={item.icon} alt="" draggable={false} /> : <PixelIcon glyph={glyph} />}
    </span>
  );
}
