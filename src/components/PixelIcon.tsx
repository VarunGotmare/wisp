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

/** Category (colour), section heading and four-letter code for a row. */
export function describe(item: ResultItem): { cat: string; section: string; code: string; glyph: Glyph } {
  switch (item.kind) {
    case "app":
      return { cat: "app", section: "Apps", code: "APP", glyph: "box" };
    case "calc":
      return { cat: "calc", section: "Calculator", code: "CALC", glyph: "calc" };
    case "system":
      return { cat: "sys", section: "Commands", code: "SYS", glyph: "moon" };
    case "web":
      return { cat: "web", section: "Web", code: "WEB", glyph: "globe" };
    case "file": {
      const ext = /\.([a-z0-9]{1,4})$/i.exec(item.title)?.[1];
      return { cat: "file", section: "Files", code: ext?.toUpperCase() ?? "FILE", glyph: "file" };
    }
    case "folder":
      return { cat: "file", section: "Files", code: "DIR", glyph: "folder" };
    case "scope":
      return { cat: "cmd", section: "Scopes", code: "CMD", glyph: "search" };
  }
}

/** The real app icon if cached, otherwise a pixel glyph in a bordered well. */
export function ResultIcon({ item }: { item: ResultItem }) {
  const { cat, glyph } = describe(item);
  return (
    <span className={`kit-well c-${cat}`} aria-hidden="true">
      {item.icon ? <img src={item.icon} alt="" draggable={false} /> : <PixelIcon glyph={glyph} />}
    </span>
  );
}
