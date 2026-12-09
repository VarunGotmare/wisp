/* Wisp launch site: the typeable launcher in the hero. Fake data, real input. */
(function () {
  "use strict";
  var Wisp = window.Wisp, $ = Wisp.$;
  var L = $("launcher");
  if (!L) return;
  var input = $("l-input"), pane = $("l-list"), tabs = $("l-tabs"), status = $("l-status"), hintsEl = $("l-hints"),
    badge = $("l-badge"), scope = $("l-scope"), scopeIco = $("l-scope-ico"), scopeName = $("l-scope-name"), chips = $("chips");

  function ic(n, cls) { return '<svg class="ic' + (cls ? " " + cls : "") + '" aria-hidden="true"><use href="#i-' + n + '"/></svg>'; }
  function key(t) { return '<span class="l-key">' + t + "</span>"; }
  function hint(keys, label, opt) { return '<span class="h' + (opt ? " opt" : "") + '">' + keys + label + "</span>"; }
  function esc(s) { return s.replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  var ENTER = ic("arrow-elbow-down-left"), UP = ic("arrow-up"), DOWN = ic("arrow-down");

  /* ---- Pretend index --------------------------------------------------------------- */
  var ROOT = "C:\\Users\\Public\\WispDemo\\";
  var APPS = ["Notepad", "Windows Terminal", "Calculator", "Paint", "Settings", "Microsoft Edge", "Visual Studio Code", "Task Manager", "Snipping Tool"];
  var CMDS = ["Lock", "Sleep", "Restart", "Shut down", "Empty Recycle Bin"];
  // [name, folder under ROOT, TYPE, icon]
  var FILES = [
    ["Reports", "files", "", "folder"],
    ["report-draft.docx", "files", "DOCX", "file"],
    ["report-cover.fig", "files\\Design", "FIG", "file"],
    ["quarterly-report.xlsx", "files", "XLSX", "file"],
    ["annual-report-2025.pdf", "files\\Reports", "PDF", "file-pdf"],
    ["budget.xlsx", "files", "XLSX", "file"],
    ["resume.pdf", "files", "PDF", "file-pdf"],
    ["notes.txt", "files", "TXT", "file"],
    ["holiday-photos", "files", "", "folder"],
    ["README.md", "wisp", "MD", "file"]
  ];
  var RECENT_ORDER = [["app", 0], ["file", 1], ["app", 1], ["file", 0]];

  /* ---- Matching ------------------------------------------------------------------- */
  function tokenScore(tok, text) {
    var i = text.indexOf(tok);
    if (i === 0) return 100;
    if (i > 0) return /[^a-z0-9]/.test(text.charAt(i - 1)) ? 80 : 60;
    var p = 0, gaps = 0;
    for (var c = 0; c < text.length && p < tok.length; c++) { if (text.charAt(c) === tok.charAt(p)) p++; else if (p) gaps++; }
    return p === tok.length ? Math.max(10, 40 - gaps) : -1;
  }
  function score(q, name, extra) {
    var toks = q.toLowerCase().split(/\s+/).filter(Boolean), n = name.toLowerCase(), hay = n + " " + (extra || "").toLowerCase(), total = 0;
    for (var i = 0; i < toks.length; i++) {
      var s = tokenScore(toks[i], hay);
      if (s < 0) return -1;
      var sn = tokenScore(toks[i], n);
      total += sn >= 0 ? Math.max(s, sn) + 20 : s;
    }
    return total;
  }
  function hl(name, q) {
    var toks = q.toLowerCase().split(/\s+/).filter(Boolean), n = name.toLowerCase(), out = "", i = 0, marks = [];
    toks.forEach(function (t) { var at = n.indexOf(t); if (at >= 0) marks.push([at, at + t.length]); });
    marks.sort(function (a, b) { return a[0] - b[0]; });
    marks.forEach(function (m) {
      if (m[0] < i) return;
      out += esc(name.slice(i, m[0])) + "<u>" + esc(name.slice(m[0], m[1])) + "</u>"; i = m[1];
    });
    return out + esc(name.slice(i));
  }

  /* ---- Maths: a tiny parser, no eval ------------------------------------------------- */
  var FN = {
    sqrt: Math.sqrt, abs: Math.abs, sin: Math.sin, cos: Math.cos, tan: Math.tan, ln: Math.log, round: Math.round, floor: Math.floor, ceil: Math.ceil,
    log: function (x, b) { return b === undefined ? Math.log10(x) : Math.log(x) / Math.log(b); }
  };
  function calc(src) {
    var s = src.replace(/\s+/g, ""), pos = 0, fancy = /[-+*\/^%(]|[a-z]\(/i.test(s.slice(1)) || /^[a-z]+\(/i.test(s);
    if (!fancy || !/\d/.test(s) || s.length > 40) return null;
    function peek() { return s.charAt(pos); }
    function fail() { throw 0; }
    function expr() { var v = term(); while (peek() === "+" || peek() === "-") { var o = s.charAt(pos++); var r = term(); v = o === "+" ? v + r : v - r; } return v; }
    function term() { var v = unary(); while (peek() === "*" || peek() === "/" || peek() === "%") { var o = s.charAt(pos++); var r = unary(); v = o === "*" ? v * r : o === "/" ? v / r : v % r; } return v; }
    function unary() { if (peek() === "-") { pos++; return -unary(); } if (peek() === "+") { pos++; return unary(); } return power(); }
    function power() { var b = atom(); if (peek() === "^") { pos++; return Math.pow(b, unary()); } return b; }
    function atom() {
      var m;
      if (peek() === "(") { pos++; var v = expr(); if (peek() !== ")") fail(); pos++; return v; }
      if ((m = /^\d*\.?\d+(e[+-]?\d+)?/i.exec(s.slice(pos)))) { pos += m[0].length; return parseFloat(m[0]); }
      if ((m = /^[a-z]+/i.exec(s.slice(pos)))) {
        var name = m[0].toLowerCase(); pos += name.length;
        if (name === "pi") return Math.PI;
        if (name === "e") return Math.E;
        if (!FN[name] || peek() !== "(") fail();
        pos++; var args = [expr()];
        while (peek() === ",") { pos++; args.push(expr()); }
        if (peek() !== ")") fail(); pos++;
        return FN[name].apply(null, args);
      }
      return fail();
    }
    try {
      var r = expr();
      if (pos !== s.length || typeof r !== "number" || !isFinite(r)) return null;
      return String(parseFloat(r.toPrecision(12)));
    } catch (e) { return null; }
  }

  /* ---- Colour ------------------------------------------------------------------- */
  function parseHex(q) {
    var m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(q.trim());
    if (!m) return null;
    var h = m[1]; if (h.length === 3) h = h.replace(/./g, "$&$&");
    return { r: parseInt(h.slice(0, 2), 16), g: parseInt(h.slice(2, 4), 16), b: parseInt(h.slice(4, 6), 16), hex: "#" + h.toUpperCase() };
  }
  function hsl(c) {
    var r = c.r / 255, g = c.g / 255, b = c.b / 255, mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2, h = 0, s = 0, d = mx - mn;
    if (d) {
      s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn);
      h = mx === r ? (g - b) / d + (g < b ? 6 : 0) : mx === g ? (b - r) / d + 2 : (r - g) / d + 4; h *= 60;
    }
    return "hsl(" + Math.round(h) + ", " + Math.round(s * 100) + "%, " + Math.round(l * 100) + "%)";
  }
  Wisp.hexOf = function (r, g, b) { return "#" + [r, g, b].map(function (v) { return ("0" + v.toString(16)).slice(-2); }).join("").toUpperCase(); };
  function contrast(c) { return (0.299 * c.r + 0.587 * c.g + 0.114 * c.b) > 150 ? "#141416" : "#ffffff"; }

  /* ---- Rendering ------------------------------------------------------------------ */
  var tab = "all", items = [], sel = 0, auto = true, autoGen = 0, lastColour = parseHex("#6fd69a");
  var TABS = { all: null, app: ["squares-four", "Apps", "var(--wisp-cat-app)"], file: ["file", "Files", "var(--wisp-cat-file)"], cmd: ["power", "Commands", "var(--wisp-cat-command)"], col: ["eyedropper", "Colour", "var(--wisp-cat-clipboard)"] };
  var HINTS_OPEN = hint(key(ENTER), "Open") + hint(key(UP) + key(DOWN), "Move") + hint(key("Alt") + key("A–P"), "Scope", 1) + hint(key("Esc"), "Clear");
  var HINTS_COPY = hint(key(ENTER), "Copy") + hint(key(UP) + key(DOWN), "Move") + hint(key("Esc"), "Clear");
  var nid = 0;

  function row(o, i) {
    var id = "l-opt-" + (nid++);
    var meta = o.run ? '<span class="l-open">' + (o.verb || "Open") + ' <span class="l-key">' + ENTER + "</span></span>" : "";
    var h = '<div class="l-row" role="option" id="' + id + '" style="--i:' + i + '"><span class="l-ico" style="color:' + o.colour + '">' + ic(o.icon) + '</span><span class="l-name">' + o.name +
      '</span><span class="l-path">' + esc(o.path || "") + '</span><span class="l-meta">' + meta + '<span class="l-alt">' + (i < 9 ? "Alt " + (i + 1) : "") + "</span><em>" + esc(o.tag || "") + "</em></span></div>";
    return { id: id, html: h, run: o.run, label: o.label };
  }
  function build(q) {
    var out = { html: "", items: [], status: "", hints: HINTS_OPEN, count: 0 };
    var pushRows = function (title, list, total) {
      out.html += '<div class="l-group" role="presentation">' + title + " <b>" + total + "</b></div>";
      list.forEach(function (o) { var r = row(o, out.items.length); out.html += "§" + r.id + "§"; out.items.push(r); });
    };
    function done() {
      out.items.forEach(function (r) { out.html = out.html.replace("§" + r.id + "§", r.html); });
      return out;
    }
    var empty = !q.trim();
    var wantAll = tab === "all", cap = wantAll ? 3 : 6;
    var num = empty ? null : calc(q), col = parseHex(q);
    if (tab === "col" || (wantAll && col)) {
      var c = col || lastColour;
      if (col) lastColour = col;
      var fmts = [["HEX", c.hex], ["RGB", "rgb(" + c.r + ", " + c.g + ", " + c.b + ")"], ["HSL", hsl(c)]];
      var html = '<div class="l-color"><div class="l-swatch" style="background:' + c.hex + ";color:" + contrast(c) + '">' + c.hex + '</div><div class="l-fmt">';
      fmts.forEach(function (f, i) {
        var id = "l-opt-" + (nid++);
        html += '<div class="l-row" role="option" id="' + id + '"><span>' + f[0] + "</span><b>" + esc(f[1]) + "</b></div>";
        out.items.push({ id: id, copy: f[1], colour: c.hex, label: f[0] });
      });
      out.html = html + "</div></div>";
      out.status = "Colour " + c.hex; out.hints = HINTS_COPY; out.count = col ? 1 : 0;
      return out;
    }
    if (num !== null && wantAll) {
      var id = "l-opt-" + (nid++);
      out.html = '<div class="l-calc" role="option" id="' + id + '"><div><div class="big dim">' + esc(q.trim()) + '</div><div class="cap">Expression</div></div>' + ic("arrow-right", "arrow") +
        '<div><div class="big">' + esc(num) + '</div><div class="cap"><i></i>Result</div></div></div>';
      out.items.push({ id: id, copy: num, label: "Result" });
      out.status = "1 result"; out.hints = HINTS_COPY; out.count = 1;
      return out;
    }
    // Apps, commands, files
    var sets = [];
    if (wantAll || tab === "app") sets.push(["Apps", "app", APPS.map(function (n, i) { return { name: n, idx: i }; }), "var(--wisp-cat-app)", "app-window"]);
    if (wantAll || tab === "cmd") sets.push(["Commands", "cmd", CMDS.map(function (n, i) { return { name: n, idx: i }; }), "var(--wisp-cat-command)", "power"]);
    if (wantAll || tab === "file") sets.push(["Files", "file", FILES.map(function (f, i) { return { name: f[0], path: ROOT + f[1], f: f, idx: i }; }), "var(--wisp-cat-file)", "file"]);
    var total = 0;
    if (empty && wantAll) {
      var rec = RECENT_ORDER.map(function (r) {
        if (r[0] === "app") return { name: esc(APPS[r[1]]), icon: "app-window", colour: "var(--wisp-cat-app)", tag: "App", run: true, label: APPS[r[1]] };
        var f = FILES[r[1]];
        return { name: esc(f[0]), icon: f[3], colour: "var(--wisp-cat-file)", path: ROOT + f[1], tag: f[2], run: true, label: f[0] };
      });
      pushRows("Recent", rec, rec.length);
      out.status = "Recent"; out.count = 0;
      return done();
    }
    sets.forEach(function (s) {
      var list = s[2].map(function (o) { return { o: o, sc: empty ? 100 - o.idx : score(q, o.name, o.path) }; })
        .filter(function (x) { return x.sc >= 0; }).sort(function (a, b) { return b.sc - a.sc; });
      if (!list.length) return;
      total += list.length;
      var shown = list.slice(0, cap).map(function (x) {
        var o = x.o;
        return { name: empty ? esc(o.name) : hl(o.name, q), icon: o.f ? o.f[3] : s[4], colour: s[3], path: o.path, tag: o.f ? o.f[2] : s[1] === "app" ? "App" : "System", run: true, label: o.name, verb: s[1] === "cmd" ? "Run" : "Open" };
      });
      pushRows(s[0], shown, list.length);
    });
    if (!total) {
      out.html = '<div class="l-empty">Nothing called “' + esc(q.trim()) + '”. Try “report”.</div>';
      out.status = "No results"; out.hints = hint(key("Esc"), "Clear"); return out;
    }
    out.count = total;
    out.status = empty ? "Your " + TABS[tab][1].toLowerCase() : total + (total === 1 ? " result" : " results");
    return done();
  }

  function setActive(i) {
    if (!items.length) { input.removeAttribute("aria-activedescendant"); return; }
    sel = (i + items.length) % items.length;
    items.forEach(function (it, j) {
      var el = $(it.id); if (!el) return;
      el.classList.toggle("sel", j === sel); el.setAttribute("aria-selected", String(j === sel));
    });
    var cur = $(items[sel].id);
    input.setAttribute("aria-activedescendant", items[sel].id);
    if (cur && pane.scrollHeight > pane.clientHeight) { // keep the selection visible without moving the page
      var t = cur.offsetTop, b = t + cur.offsetHeight;
      if (t < pane.scrollTop) pane.scrollTop = t - 8; else if (b > pane.scrollTop + pane.clientHeight) pane.scrollTop = b - pane.clientHeight + 8;
    }
  }
  var autoShown = false;
  function syncOpen() {
    var open = autoShown || input.value.length > 0 || tab !== "all" || L.contains(document.activeElement);
    L.classList.toggle("open", open);
    input.setAttribute("aria-expanded", String(open));
  }
  function render() {
    var q = input.value, r = build(q);
    pane.innerHTML = r.html; items = r.items; status.textContent = r.status; hintsEl.innerHTML = r.hints;
    badge.hidden = !q.trim() || !r.count; badge.textContent = r.count;
    L.classList.toggle("typing", q.length > 0);
    var t = TABS[tab];
    scope.hidden = !t;
    if (t) { scopeIco.innerHTML = ic(t[0]); scopeIco.style.color = t[2]; scopeName.textContent = t[1]; }
    tabs.querySelectorAll(".l-tab").forEach(function (b) { var on = b.getAttribute("data-tab") === tab; b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); });
    chips.querySelectorAll(".chip").forEach(function (c) { c.classList.toggle("on", c.getAttribute("data-q") === q); });
    setActive(0); syncOpen();
  }
  function setTab(t) { tab = t; render(); }

  function activate(i) {
    var it = items[i]; if (!it) return;
    if (it.copy) { Wisp.copy(it.copy); Wisp.toast("Copied " + it.copy, it.colour); }
    else Wisp.toast("Pretend-" + (/^(Lock|Sleep|Restart|Shut down|Empty)/.test(it.label) ? "ran " : "opened ") + it.label);
  }

  /* ---- Events ------------------------------------------------------------------- */
  function stopAuto() { if (auto) { auto = false; autoGen++; autoShown = false; } }
  L.addEventListener("pointerdown", stopAuto);
  chips.addEventListener("pointerdown", stopAuto);
  input.addEventListener("focus", stopAuto);
  input.addEventListener("input", function () { stopAuto(); render(); });
  input.addEventListener("keydown", function (e) {
    stopAuto();
    if (e.key === "ArrowDown") { e.preventDefault(); setActive(sel + 1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setActive(sel - 1); }
    else if (e.key === "Enter") { e.preventDefault(); activate(sel); }
    else if (e.key === "Escape") { e.preventDefault(); if (input.value) { input.value = ""; render(); } else if (tab !== "all") setTab("all"); else input.blur(); }
    else if (e.altKey && !e.ctrlKey && !e.metaKey) {
      var k = e.key.toLowerCase(), map = { a: "app", f: "file", p: "cmd", c: "col", "0": "all" };
      if (map[k]) { e.preventDefault(); setTab(map[k]); }
      else if (/^[1-9]$/.test(k)) { e.preventDefault(); setActive(+k - 1); activate(+k - 1); }
    }
  });
  tabs.addEventListener("click", function (e) {
    var b = e.target.closest(".l-tab"); if (!b) return;
    stopAuto(); setTab(b.getAttribute("data-tab")); if (!Wisp.isTouch) input.focus({ preventScroll: true });
  });
  pane.addEventListener("mousedown", function (e) { e.preventDefault(); }); // keep focus in the field
  pane.addEventListener("mousemove", function (e) {
    var el = e.target.closest("[role=option]"); if (!el) return;
    var j = items.findIndex(function (it) { return it.id === el.id; }); if (j >= 0 && j !== sel) setActive(j);
  });
  pane.addEventListener("click", function (e) {
    var el = e.target.closest("[role=option]"); if (!el) return;
    var j = items.findIndex(function (it) { return it.id === el.id; }); if (j >= 0) { setActive(j); activate(j); }
  });
  L.addEventListener("focusout", function () { setTimeout(syncOpen, 0); });
  L.addEventListener("focusin", syncOpen);

  function typeInto(text, instant) {
    var g = ++autoGen;
    if (instant || Wisp.reduce()) { input.value = text; render(); return; }
    input.value = ""; render(); var i = 0;
    (function step() { if (g !== autoGen) return; i++; input.value = text.slice(0, i); render(); if (i < text.length) setTimeout(step, 38); })();
  }
  chips.addEventListener("click", function (e) {
    var c = e.target.closest(".chip"); if (!c) return;
    stopAuto(); tab = "all"; typeInto(c.getAttribute("data-q"));
    if (!Wisp.isTouch) input.focus({ preventScroll: true });
  });

  /* Alt+Space and "/" bring the launcher up. */
  function focusLauncher(scroll) {
    stopAuto();
    var r = L.getBoundingClientRect(), inView = r.top < innerHeight * 0.8 && r.bottom > 80;
    if (scroll && !inView) window.scrollTo({ top: 0, behavior: Wisp.reduce() ? "auto" : "smooth" });
    input.focus({ preventScroll: true });
  }
  document.addEventListener("keydown", function (e) {
    if (e.altKey && !e.ctrlKey && !e.metaKey && (e.code === "Space" || e.key === " ")) { e.preventDefault(); focusLauncher(true); return; }
    if (e.key === "/" && !e.ctrlKey && !e.metaKey && !e.altKey) {
      var t = e.target, tag = t && t.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || (t && t.isContentEditable)) return;
      if (t && t.closest && t.closest("#dlg, #dlgstage")) return;
      var r = L.getBoundingClientRect();
      if (r.bottom > 60 && r.top < innerHeight) { e.preventDefault(); focusLauncher(false); }
    }
  });

  /* ---- Demo loop: types by itself until the visitor touches anything ---------------------- */
  var SCENES = ["report", "2^10", "#6fd69a", "note"];
  function sleep(ms, g) { return new Promise(function (res, rej) { setTimeout(function () { g === autoGen ? res() : rej(); }, ms); }); }
  var offscreen = false;
  if ("IntersectionObserver" in window) new IntersectionObserver(function (e) { offscreen = !e[0].isIntersecting; }, { threshold: 0.2 }).observe(L);
  async function demo() {
    var g = autoGen;
    try {
      await sleep(1200, g);
      for (var n = 0; ; n = (n + 1) % SCENES.length) {
        while (offscreen) await sleep(400, g);
        var q = SCENES[n]; autoShown = true; tab = "all";
        for (var i = 1; i <= q.length; i++) { input.value = q.slice(0, i); render(); await sleep(70 + Math.random() * 60, g); }
        await sleep(2600, g);
        for (var k = q.length - 1; k >= 0; k--) { input.value = q.slice(0, k); render(); await sleep(26, g); }
        autoShown = false; render(); await sleep(700, g);
      }
    } catch (e) { /* stopped by the visitor */ }
  }

  render();
  if (Wisp.reduce()) { auto = false; autoShown = false; input.value = "report"; render(); L.classList.add("open"); }
  else demo();
})();
