/** Text that should open the colour view: a hex code or a colour function.
 *  Colour names stay ordinary searches (they get a row of their own). */
export function looksLikeColor(text: string): boolean {
  return /^\s*(#([0-9a-f]{3}|[0-9a-f]{6}([0-9a-f]{2})?)|(rgba?|hsla?|hsv|hsb|oklch|cmyk)\s*\(.*\))\s*;?\s*$/i.test(text);
}
