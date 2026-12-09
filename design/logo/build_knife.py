"""Builds design/logo/final/ and design/logo-knife.html from knife_masters.py.
Run: python design/logo/build_knife.py   (needs Pillow)"""
import io
import struct
import sys
from pathlib import Path

from PIL import Image

sys.dont_write_bytecode = True
from knife_masters import PICK, VARIANTS, WORD, at, zoom  # noqa: E402

HERE = Path(__file__).parent
OUT = HERE / "final"
WHITE, BLACK, KEY = (255, 255, 255, 255), (0, 0, 0, 255), (20, 20, 22, 255)


def path(g, dx=0, dy=0):
    d = []
    for y, row in enumerate(g):
        x = 0
        while x < len(row):
            if row[x]:
                e = x
                while e < len(row) and row[e]:
                    e += 1
                d.append(f"M{x + dx} {y + dy}h{e - x}v1h{x - e}z")
                x = e
            else:
                x += 1
    return "".join(d)


def svg(w, h, d, label="Wisp"):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" '
            f'shape-rendering="crispEdges" role="img" aria-label="{label}"><path fill="currentColor" d="{d}"/></svg>\n')


def png(g, colour):
    n = len(g)
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    im.putdata([colour if v else (0, 0, 0, 0) for r in g for v in r])
    return im


def dilate(g, r):
    n = len(g)
    return [[any(g[j][i] for j in range(max(0, y - r), min(n, y + r + 1))
                 for i in range(max(0, x - r), min(n, x + r + 1))) for x in range(n)] for y in range(n)]


def keylined(m, size):
    """White mark with a dark outline: one file that reads on light and dark."""
    g = at(m, size)
    width = max(1, size // 64)  # 1px up to 64, then 2 at 128, 4 at 256, 8 at 512
    im = png(dilate(g, width), KEY)
    im.alpha_composite(png(g, WHITE))
    return im


def write_ico(file, images):
    blobs = []
    for im in images:
        b = io.BytesIO()
        im.save(b, "PNG")
        blobs.append(b.getvalue())
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    for im, blob in zip(images, blobs):
        s = im.width % 256
        head += struct.pack("<BBBBHHII", s, s, 0, 0, 1, 32, len(blob), offset)
        offset += len(blob)
    file.write_bytes(head + b"".join(blobs))


def lockup(m):
    """Mark on its 32 grid + the 14-row wordmark at 2x, baseline (row 11) on the handle;
    the p descender hangs 4px below the mark."""
    word = zoom([[c == "#" for c in r] for r in WORD], 2)
    return 35 + len(word[0]) + 1, 6 + len(word), path(m[32]) + path(word, 35, 6)


def assets():
    m = VARIANTS[PICK][2]
    OUT.mkdir(exist_ok=True)
    for s, g in m.items():
        (OUT / f"wisp-mark-{s}.svg").write_text(svg(s, s, path(g)), encoding="utf-8")
    word = [[c == "#" for c in r] for r in WORD]
    (OUT / "wisp-wordmark.svg").write_text(svg(len(word[0]), len(word), path(word)), encoding="utf-8")
    (OUT / "wisp-lockup.svg").write_text(svg(*lockup(m)), encoding="utf-8")
    for s in (16, 24, 32, 48, 64, 128, 256, 512):
        for name, colour in (("white", WHITE), ("black", BLACK)):
            png(at(m, s), colour).save(OUT / f"wisp-{name}-{s}.png")
    for s in (32, 128, 256, 512):
        keylined(m, s).save(OUT / f"wisp-app-{s}.png")
    for s in (16, 20, 24, 32):
        png(at(m, s), WHITE).save(OUT / f"tray-dark-{s}.png")   # for a dark taskbar
        png(at(m, s), BLACK).save(OUT / f"tray-light-{s}.png")  # for a light taskbar
    # 32 first: Tauri takes the first layer as the default window icon.
    write_ico(OUT / "icon.ico", [keylined(m, s) for s in (32, 16, 20, 24, 40, 48, 64, 128, 256)])


# ------------------------------------------------------------------ page
SIZES = (16, 20, 24, 32, 48, 64, 128, 256)


def sym(key, size):
    """Symbol id + grid for the master that serves this size."""
    m = VARIANTS[key][2]
    if size in (16, 20, 24, 32, 48):
        return f"{key}{size}", at(m, size)
    return f"{key}32", m[32]


def use(key, size, extra=""):
    sid, g = sym(key, size)
    return f'<svg width="{size}" height="{size}" viewBox="0 0 {len(g)} {len(g)}" {extra}><use href="#{sid}"/></svg>'


def keyed(size):
    b = io.BytesIO()
    keylined(VARIANTS[PICK][2], size).save(b, "PNG")
    import base64
    return (f'<img width="{size}" height="{size}" alt="Wisp app icon {size}px" '
            f'src="data:image/png;base64,{base64.b64encode(b.getvalue()).decode()}">')


def page():
    symbols = "".join(
        f'<symbol id="{k}{s}" viewBox="0 0 {s} {s}"><path d="{path(sym(k, s)[1])}"/></symbol>'
        for k in VARIANTS for s in (16, 20, 24, 32, 48))

    def ramp(k, theme):
        return f'<div class="ramp {theme}">' + "".join(
            f"<figure>{use(k, s)}<figcaption>{s}</figcaption></figure>" for s in SIZES) + "</div>"

    variants = "".join(
        f'<section><h3>{name}{" <b>My pick</b>" if k == PICK else ""}</h3><p>{why}</p>'
        f'{ramp(k, "dark")}{ramp(k, "light")}</section>'
        for k, (name, why, _) in VARIANTS.items())

    def zoomed(k):
        return "".join(
            f'<figure><svg width="192" height="192" viewBox="0 0 {s} {s}"><use href="#{k}{s}"/></svg>'
            f"<figcaption>{s} master</figcaption></figure>" for s in (16, 24, 32, 48))

    neighbours = ('<span class="ph" style="background:#3b82f6"></span><span class="ph" style="background:#f59e0b"></span>'
                  '<span class="ph" style="background:#64748b"></span>')

    def taskbar(theme):
        trays = "".join(f'<span title="{VARIANTS[k][0]}">{use(k, 16)}</span>' for k in VARIANTS)
        return (f'<div class="bar {theme}"><div class="mid">{neighbours}'
                f'<span class="app on">{use(PICK, 24)}</span></div>'
                f'<div class="tray">{use(PICK, 16)}<i></i><span class="clock">14:32<br>09-12-2026</span></div></div>'
                f'<div class="bar compare {theme}"><span class="lbl">tray at 16px: A, B, C</span>{trays}</div>')

    def start(theme):
        tiles = "".join(
            f'<div class="tile"><span class="ph big" style="background:{c}"></span><em>{n}</em></div>'
            for n, c in (("Files", "#f59e0b"), ("Terminal", "#475569"), ("Photos", "#3b82f6")))
        return (f'<div class="start {theme}">{tiles}<div class="tile hl">{use(PICK, 32)}<em>Wisp</em></div>'
                f'<div class="tile hl">{keyed(32)}<em>Wisp (.ico)</em></div></div>')

    w, h, d = lockup(VARIANTS[PICK][2])

    def lock(theme):
        big = f'<svg width="{w * 4}" height="{h * 4}" viewBox="0 0 {w} {h}"><path d="{d}"/></svg>'
        small = f'<svg width="{w}" height="{h}" viewBox="0 0 {w} {h}"><path d="{d}"/></svg>'
        return f'<div class="lock {theme}">{big}{small}</div>'

    def ico(theme):
        return f'<div class="ramp {theme}">' + "".join(
            f"<figure>{keyed(s)}<figcaption>{s}</figcaption></figure>" for s in (16, 20, 24, 32, 48, 64, 128)) + "</div>"

    html = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Wisp logo – pocket knife</title>
<style>
:root{{color-scheme:dark}}
body{{margin:0;padding:32px 24px 64px;background:#131316;color:#e8e8ea;font:14px/1.5 Inter,"Segoe UI Variable","Segoe UI",system-ui,sans-serif}}
main{{max-width:900px;margin:0 auto}}
h1{{font-size:22px;margin:0 0 4px}} h2{{font-size:16px;margin:48px 0 8px}} h3{{font-size:14px;margin:24px 0 0}}
p{{margin:4px 0 12px;color:#a1a1aa;max-width:68ch}} h3 b{{font-size:11px;border:1px solid currentColor;border-radius:99px;padding:1px 8px;margin-left:8px}}
svg{{fill:currentColor;shape-rendering:crispEdges;display:block;flex:none}} img{{image-rendering:pixelated;display:block}}
figure{{margin:0;display:flex;flex-direction:column;align-items:center;gap:8px}} figcaption{{font-size:11px;opacity:.55}}
.dark{{background:#1c1c1f;color:#fff}} .light{{background:#f3f3f5;color:#000}}
.ramp,.zoom,.lock{{display:flex;align-items:flex-end;gap:24px;padding:20px;border-radius:12px;overflow-x:auto;margin-bottom:8px}}
.lock{{align-items:center;gap:48px}}
.bar{{display:flex;align-items:center;height:48px;border-radius:10px;padding:0 12px;margin-bottom:8px;position:relative;gap:8px}}
.bar.dark{{background:#202020}} .bar.light{{background:#eeeff2}}
.mid{{display:flex;gap:4px;margin:0 auto 0 30%}} .mid>span{{box-sizing:border-box;width:40px;height:40px;border-radius:6px;display:grid;place-items:center}}
.ph{{width:24px;height:24px;border-radius:6px;background-clip:content-box;padding:8px}}
.app.on{{background:rgba(128,128,128,.18);border-bottom:0}}
.tray{{display:flex;align-items:center;gap:12px}} .tray i{{width:14px;height:14px;border:2px solid currentColor;border-radius:99px;opacity:.7}}
.clock{{font-size:11px;line-height:1.35;text-align:right}}
.compare{{gap:20px;height:36px}} .lbl{{font-size:11px;opacity:.55;margin-right:auto}}
.start{{display:flex;flex-wrap:wrap;gap:8px;padding:20px;border-radius:12px;margin-bottom:8px}}
.tile{{width:96px;height:84px;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;border-radius:6px}}
.tile em{{font-style:normal;font-size:12px}} .tile.hl{{background:rgba(128,128,128,.16)}}
.ph.big{{width:32px;height:32px;padding:0}}
code{{background:#26262b;border-radius:4px;padding:1px 5px;font-size:12px}}
</style></head><body><main>
<svg width="0" height="0" style="position:absolute" aria-hidden="true">{symbols}</svg>
<h1>Wisp logo – pocket knife</h1>
<p>Mark 07, redrawn. Tools now pivot from the two ends of the handle, so the gap between them survives at 16px.
The handle has one pivot pin and a grip slot (two matching rivets looked like a face). One colour, transparent, hard pixels. Sizes are CSS px: at 100% display scaling they are exact; at 125% or 150% the browser resamples them.</p>

<h2>Three variations</h2>
{variants}

<h2>Pick: A · Duo</h2>
<p>Two tools say “multitool” and still leave a wide gap at 16px. B’s three tools sit 1px apart there and merge when scaled;
C is the clearest shape but loses the toolkit idea.</p>
<div class="zoom dark">{zoomed(PICK)}</div>
<p>16 and 24 are placed pixel by pixel; 32 and 48 are drawn on their own grids. 20 and 40 are the 16 and 32 masters with padding.
64, 128, 256 and 512 are exact multiples of 32, so the pixels stay square.</p>

<h2>Taskbar and tray</h2>
{taskbar("dark")}{taskbar("light")}

<h2>Start menu tile</h2>
<p>Left tile: the plain one-colour mark. Right tile: what the shipped .ico would show.</p>
{start("dark")}{start("light")}

<h2>Wordmark lockup</h2>
<p>“wisp” is drawn on the same grid as the mark, with 2px strokes, rather than set in Inter: the edges match, there is no font to
ship or license, and it exports as one SVG. Inter stays the UI text face.</p>
{lock("dark")}{lock("light")}

<h2>Colour on both Windows themes</h2>
<p><b>App icon (.ico):</b> an .ico cannot follow the theme, so it is the white mark with a near-black pixel outline.
Black alone vanishes on a dark taskbar and white alone on a light one.</p>
{ico("dark")}{ico("light")}
<p><b>Tray:</b> swap at runtime between <code>tray-dark-*.png</code> (white, for a dark taskbar) and
<code>tray-light-*.png</code> (black, for a light one). Follow <code>SystemUsesLightTheme</code> under
<code>HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize</code>, not <code>AppsUseLightTheme</code>:
Windows lets the taskbar and apps differ. Pick 16, 20, 24 or 32 to match 100, 125, 150 or 200% scaling.</p>
</main></body></html>
"""
    (HERE.parent / "logo-knife.html").write_text(html, encoding="utf-8")


if __name__ == "__main__":
    assets()
    page()
    ico = Image.open(OUT / "icon.ico")
    print("ico sizes:", sorted(ico.info["sizes"]), "| files:", len(list(OUT.iterdir())))
