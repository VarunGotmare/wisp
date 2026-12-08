// The action panel's edge lens (design/mockup.html): a displacement map whose
// R and G hold the x and y offset (128 = none). Pixels within BEZEL of the
// rounded edge sample from further inside, which reads as thick curved glass.
const BEZEL = 18;

export function drawLens(panel: HTMLElement, map: SVGFEImageElement) {
  const w = panel.offsetWidth;
  const h = panel.offsetHeight;
  const r = parseFloat(getComputedStyle(panel).borderTopLeftRadius) || 0;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const img = ctx.createImageData(w, h);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const px = x + 0.5 - w / 2;
      const py = y + 0.5 - h / 2;
      const qx = Math.abs(px) - (w / 2 - r);
      const qy = Math.abs(py) - (h / 2 - r);
      const ox = Math.max(qx, 0);
      const oy = Math.max(qy, 0);
      const len = Math.hypot(ox, oy);
      const inside = r - len - Math.min(Math.max(qx, qy), 0);
      const nx = len ? ox / len : qx > qy ? 1 : 0;
      const ny = len ? oy / len : qx > qy ? 0 : 1;
      const k = Math.max(0, 1 - Math.max(inside, 0) / BEZEL) ** 2;
      const i = (y * w + x) * 4;
      img.data[i] = 128 - Math.sign(px) * nx * k * 127;
      img.data[i + 1] = 128 - Math.sign(py) * ny * k * 127;
      img.data[i + 2] = 128;
      img.data[i + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);
  map.setAttribute("width", String(w));
  map.setAttribute("height", String(h));
  map.setAttribute("href", canvas.toDataURL());
}
