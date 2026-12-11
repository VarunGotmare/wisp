/* Wisp launch site: the colour picker, brightness and dialog-bar toys. No dependencies. */
(function () {
  "use strict";
  var Wisp = window.Wisp, $ = Wisp.$;
  function esc(s) { return s.replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  function ic(n) { return '<svg class="ic" aria-hidden="true"><use href="#i-' + n + '"/></svg>'; }
  function hex2(r, g, b) { return "#" + [r, g, b].map(function (v) { return ("0" + v.toString(16)).slice(-2); }).join("").toUpperCase(); }
  function clamp(v, a, b) { return Math.max(a, Math.min(b, v)); }

  /* ============================== Colour picker ============================== */
  (function () {
    var cv = $("pick-cv"), stage = $("pick"), pill = $("pick-pill"), zoom = $("pick-zoom"), hexEl = $("pick-hex"), recentEl = $("pick-recent");
    if (!cv) return;
    var ctx = cv.getContext("2d", { willReadFrequently: true }), zctx = zoom.getContext("2d");
    var W = 0, H = 0, S = 1, pos = null, picked = [];
    var dots = recentEl.querySelector(".recent-dots");

    function art() {
      var g = ctx.createLinearGradient(0, 0, W, 0);
      ["#ff9b6a", "#e84a8a", "#6c4bff", "#29a8ea", "#6fd69a", "#ffe14d"].forEach(function (c, i, a) { g.addColorStop(i / (a.length - 1), c); });
      ctx.fillStyle = g; ctx.fillRect(0, 0, W, H);
      var v = ctx.createLinearGradient(0, 0, 0, H);
      v.addColorStop(0, "rgba(255,255,255,.55)"); v.addColorStop(.45, "rgba(255,255,255,0)"); v.addColorStop(1, "rgba(0,0,0,.6)");
      ctx.fillStyle = v; ctx.fillRect(0, 0, W, H);
      function rr(x, y, w, h, r, c) { ctx.fillStyle = c; ctx.beginPath(); ctx.roundRect ? ctx.roundRect(x * W, y * H, w * W, h * H, r * S) : ctx.rect(x * W, y * H, w * W, h * H); ctx.fill(); }
      rr(.06, .62, .2, .3, 14, "#101014"); rr(.29, .62, .13, .3, 14, "#f5f5f7"); rr(.45, .62, .13, .3, 14, "#6fd69a");
      rr(.61, .62, .13, .3, 14, "#ffe14d"); rr(.77, .62, .17, .3, 14, "#a77bff");
      // a checker patch: hard edges to zoom in on
      var cs = 10 * S, cx = W * .1, cy = H * .12;
      for (var i = 0; i < 8; i++) for (var j = 0; j < 4; j++) { ctx.fillStyle = (i + j) % 2 ? "#426ee8" : "#f5f5f7"; ctx.fillRect(cx + i * cs, cy + j * cs, cs, cs); }
      ctx.fillStyle = "#101014"; ctx.beginPath(); ctx.arc(W * .8, H * .27, 34 * S, 0, 7); ctx.fill();
      ctx.fillStyle = "#ff4fd8"; ctx.beginPath(); ctx.arc(W * .8, H * .27, 18 * S, 0, 7); ctx.fill();
    }
    function size() {
      var r = stage.getBoundingClientRect();
      S = Math.min(window.devicePixelRatio || 1, 2);
      W = Math.max(1, Math.round(r.width * S)); H = Math.max(1, Math.round(r.height * S));
      cv.width = W; cv.height = H; art();
      if (pos) show(pos.x, pos.y);
    }
    function sample(x, y) {
      var px = clamp(Math.round(x * S), 0, W - 1), py = clamp(Math.round(y * S), 0, H - 1), d = ctx.getImageData(px, py, 1, 1).data;
      return { hex: hex2(d[0], d[1], d[2]), px: px, py: py };
    }
    function show(x, y) {
      pos = { x: x, y: y };
      var s = sample(x, y);
      zctx.imageSmoothingEnabled = false; zctx.clearRect(0, 0, 13, 13);
      zctx.drawImage(cv, s.px - 6, s.py - 6, 13, 13, 0, 0, 13, 13);
      zctx.strokeStyle = "#fff"; zctx.lineWidth = 1; zctx.strokeRect(6, 6, 1, 1);
      hexEl.textContent = s.hex;
      var pw = pill.offsetWidth || 130, ph = pill.offsetHeight || 64, sw = stage.clientWidth, sh = stage.clientHeight;
      var left = x + 20, top = y + 20;
      if (left + pw > sw - 6) left = x - 20 - pw;
      if (top + ph > sh - 6) top = y - 20 - ph;
      pill.style.transform = "translate(" + Math.round(Math.max(6, left)) + "px," + Math.round(Math.max(6, top)) + "px)";
      pill.classList.add("on");
      return s.hex;
    }
    function local(e) { var r = cv.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; }
    function renderRecent() {
      dots.innerHTML = "";
      for (var i = 0; i < 5; i++) {
        if (picked[i]) {
          var b = document.createElement("button"); b.type = "button"; b.style.background = picked[i]; b.setAttribute("aria-label", "Copy " + picked[i]); b.title = picked[i];
          b.addEventListener("click", (function (h) { return function () { Wisp.copy(h); Wisp.toast("Copied " + h, h); }; })(picked[i]));
          dots.appendChild(b);
        } else dots.appendChild(document.createElement("i"));
      }
    }
    function pick() {
      if (!pos) return;
      var h = show(pos.x, pos.y);
      Wisp.copy(h); Wisp.toast("Copied " + h, h);
      picked = [h].concat(picked.filter(function (c) { return c !== h; })).slice(0, 5);
      renderRecent();
    }
    cv.addEventListener("pointermove", function (e) { var p = local(e); show(p.x, p.y); });
    cv.addEventListener("pointerdown", function (e) { var p = local(e); show(p.x, p.y); });
    cv.addEventListener("pointerleave", function (e) { if (e.pointerType === "mouse") pill.classList.remove("on"); });
    cv.addEventListener("click", function (e) { var p = local(e); pos = p; pick(); });
    cv.addEventListener("focus", function () { if (!pos) pos = { x: stage.clientWidth * .3, y: stage.clientHeight * .5 }; show(pos.x, pos.y); });
    cv.addEventListener("blur", function () { pill.classList.remove("on"); });
    cv.addEventListener("keydown", function (e) {
      var step = e.shiftKey ? 24 : 6, d = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[e.key];
      if (d) { e.preventDefault(); pos = pos || { x: 40, y: 40 }; show(clamp(pos.x + d[0], 0, stage.clientWidth - 1), clamp(pos.y + d[1], 0, stage.clientHeight - 1)); }
      else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); pick(); }
    });
    renderRecent();
    size();
    if ("ResizeObserver" in window) new ResizeObserver(function () { size(); }).observe(stage); else window.addEventListener("resize", size);
  })();

  /* ============================== Brightness ============================== */
  (function () {
    var root = $("bri");
    if (!root) return;
    var vals = [70, 45], linked = false, inView = false;
    var sl = [$("sl-0"), $("sl-1")], mon = [$("mon-0"), $("mon-1")], out = [$("bri-v0"), $("bri-v1")], link = $("bri-link");
    function paint(i) {
      var v = vals[i], f = v / 100;
      sl[i].style.setProperty("--f", f);
      sl[i].setAttribute("aria-valuenow", v); sl[i].setAttribute("aria-valuetext", v + "%");
      out[i].textContent = v + "%";
      mon[i].style.setProperty("--mb", (0.1 + 0.9 * f).toFixed(3));
    }
    function set(i, v, fromLink) {
      v = clamp(Math.round(v), 0, 100);
      var delta = v - vals[i];
      if (!delta) return;
      vals[i] = v; paint(i);
      if (linked && !fromLink) sl.forEach(function (_, j) { if (j !== i) set(j, vals[j] + delta, true); });
    }
    sl.forEach(function (el, i) {
      function fromX(e) { var r = el.getBoundingClientRect(); return clamp((e.clientX - r.left - 15) / Math.max(1, r.width - 30), 0, 1) * 100; }
      el.addEventListener("pointerdown", function (e) { el.setPointerCapture(e.pointerId); el.classList.add("drag"); el.focus({ preventScroll: true }); set(i, fromX(e)); });
      el.addEventListener("pointermove", function (e) { if (el.hasPointerCapture && el.hasPointerCapture(e.pointerId)) set(i, fromX(e)); });
      var end = function () { el.classList.remove("drag"); };
      el.addEventListener("pointerup", end); el.addEventListener("pointercancel", end);
      el.addEventListener("keydown", function (e) {
        var d = { ArrowRight: 5, ArrowUp: 5, ArrowLeft: -5, ArrowDown: -5, PageUp: 10, PageDown: -10 }[e.key];
        if (e.ctrlKey && e.altKey) return; // handled below for every monitor
        if (d) { e.preventDefault(); set(i, vals[i] + d); }
        else if (e.key === "Home") { e.preventDefault(); set(i, 0); }
        else if (e.key === "End") { e.preventDefault(); set(i, 100); }
      });
    });
    link.addEventListener("click", function () { linked = !linked; link.setAttribute("aria-checked", String(linked)); });
    // Ctrl+Alt+Up / Down moves every monitor, like the real shortcut.
    if ("IntersectionObserver" in window) new IntersectionObserver(function (e) { inView = e[0].isIntersecting; }, { threshold: 0.4 }).observe(root);
    document.addEventListener("keydown", function (e) {
      if (!(e.ctrlKey && e.altKey) || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
      if (!inView) return;
      e.preventDefault();
      var d = e.key === "ArrowUp" ? 5 : -5;
      var was = linked; linked = false; sl.forEach(function (_, i) { set(i, vals[i] + d); }); linked = was;
    });
    vals.forEach(function (_, i) { paint(i); });
  })();

  /* ============================== Dialog bar ============================== */
  (function () {
    var dlg = $("dlg"), bar = $("kitbar"), kin = $("kb-input"), klist = $("kb-list"), files = $("dlg-files"), addr = $("dlg-addr"), sh = $("dlg-sh"), btn = $("slash-btn");
    if (!dlg) return;
    var FS = {
      "Desktop": [["screenshots", "dir"], ["todo.txt"], ["wallpaper.png"], ["invoice-march.pdf"]],
      "Desktop\\screenshots": [["shot-01.png"], ["shot-02.png"], ["shot-03.png"]],
      "Documents": [["Reports", "dir"], ["Letters", "dir"], ["budget.xlsx"], ["resume.pdf"], ["notes.txt"]],
      "Documents\\Reports": [["annual-report-2025.pdf"], ["quarterly-report.xlsx"], ["report-draft.docx"]],
      "Documents\\Letters": [["cover-letter.docx"], ["landlord.pdf"]],
      "Downloads": [["Wisp_0.2.3_x64-setup.exe"], ["receipt.pdf"], ["archive.zip"]],
      "Pictures": [["Holiday", "dir"], ["portrait.jpg"], ["banner.png"]],
      "Pictures\\Holiday": [["beach.jpg"], ["sunset.jpg"], ["mountain.jpg"], ["friends.jpg"]],
      "Projects": [["wisp", "dir"], ["website", "dir"], ["ideas.md"]],
      "Projects\\wisp": [["src", "dir"], ["README.md"], ["LICENSE"], ["package.json"]],
      "Projects\\wisp\\src": [["main.tsx"], ["App.tsx"]],
      "Projects\\website": [["index.html"], ["site.css"]]
    };
    var ORDER = ["Documents\\Reports", "Downloads", "Pictures\\Holiday", "Projects\\wisp", "Desktop", "Documents"];
    var cur = "Documents", sel = 0, rows = [];
    function leaf(p) { return p.slice(p.lastIndexOf("\\") + 1); }
    function kind(name, t) {
      if (t === "dir") return ["folder", "File folder"];
      var e = (name.split(".").pop() || "").toLowerCase();
      if (name.indexOf(".") < 0) return ["file", "File"];
      return [e === "pdf" ? "file-pdf" : "file", e === "pdf" ? "PDF Document" : e.toUpperCase() + " File"];
    }
    function go(path) {
      cur = path;
      var parts = path.split("\\");
      addr.innerHTML = "<span>This PC</span><i>›</i>" + parts.map(function (p, i) { return "<span>" + esc(p) + "</span>" + (i < parts.length - 1 ? "<i>›</i>" : ""); }).join("");
      sh.textContent = "Search " + leaf(path);
      var h = '<div class="df-head"><span>Name</span><span>Type</span></div>';
      (FS[path] || []).forEach(function (f, i) {
        var k = kind(f[0], f[1]), dest = f[1] === "dir" ? path + "\\" + f[0] : "";
        h += '<div class="df' + (f[1] === "dir" ? " dir" : "") + '" style="--i:' + i + '"' + (dest ? ' data-go="' + esc(dest) + '"' : "") + "><span>" + ic(k[0]) + esc(f[0]) + "</span><small>" + k[1] + "</small></div>";
      });
      files.innerHTML = h;
      files.classList.remove("go"); void files.offsetWidth; files.classList.add("go");
      addr.classList.add("flash"); setTimeout(function () { addr.classList.remove("flash"); }, 700);
    }
    dlg.addEventListener("click", function (e) {
      var t = e.target.closest("[data-go]");
      if (t && FS[t.getAttribute("data-go")]) go(t.getAttribute("data-go"));
    });

    function tokenScore(tok, text) {
      var i = text.indexOf(tok);
      if (i >= 0) return i === 0 || /[^a-z0-9]/.test(text.charAt(i - 1)) ? 90 : 60;
      var p = 0; for (var c = 0; c < text.length && p < tok.length; c++) if (text.charAt(c) === tok.charAt(p)) p++;
      return p === tok.length ? 25 : -1;
    }
    function find(q) {
      var all = Object.keys(FS);
      if (!q.trim()) return ORDER.slice();
      var toks = q.toLowerCase().split(/\s+/).filter(Boolean);
      return all.map(function (p) {
        var name = leaf(p).toLowerCase(), full = p.toLowerCase(), s = 0;
        for (var i = 0; i < toks.length; i++) {
          var a = tokenScore(toks[i], name), b = tokenScore(toks[i], full);
          if (a < 0 && b < 0) return null;
          s += Math.max(a + 30, b);
        }
        return { p: p, s: s };
      }).filter(Boolean).sort(function (x, y) { return y.s - x.s || x.p.length - y.p.length; }).map(function (x) { return x.p; });
    }
    function mark(name, q) {
      var toks = q.toLowerCase().split(/\s+/).filter(Boolean), n = name.toLowerCase(), at = -1, len = 0;
      for (var i = 0; i < toks.length; i++) { var k = n.indexOf(toks[i]); if (k >= 0) { at = k; len = toks[i].length; break; } }
      return at < 0 ? esc(name) : esc(name.slice(0, at)) + "<u>" + esc(name.slice(at, at + len)) + "</u>" + esc(name.slice(at + len));
    }
    function renderBar() {
      var list = find(kin.value).slice(0, 5); rows = list;
      if (!list.length) { klist.innerHTML = '<div class="kb-empty">No folder like that.</div>'; kin.removeAttribute("aria-activedescendant"); return; }
      klist.innerHTML = list.map(function (p, i) {
        var parent = p.indexOf("\\") > 0 ? p.slice(0, p.lastIndexOf("\\")) : "This PC";
        return '<div class="kb-row" role="option" id="kb-' + i + '" data-i="' + i + '">' + ic("folder") + "<b>" + mark(leaf(p), kin.value) + "</b><span>" + esc(parent) + "</span></div>";
      }).join("");
      setSel(0);
    }
    function setSel(i) {
      if (!rows.length) return;
      sel = (i + rows.length) % rows.length;
      klist.querySelectorAll(".kb-row").forEach(function (r, j) { r.classList.toggle("sel", j === sel); r.setAttribute("aria-selected", String(j === sel)); });
      kin.setAttribute("aria-activedescendant", "kb-" + sel);
    }
    function openBar() {
      if (!bar.hidden) { kin.focus({ preventScroll: true }); return; }
      bar.hidden = false; kin.value = ""; renderBar(); kin.focus({ preventScroll: true });
    }
    function closeBar(refocus) {
      if (bar.hidden) return;
      bar.hidden = true;
      if (refocus) dlg.focus({ preventScroll: true });
    }
    function choose(i) { if (rows[i]) { go(rows[i]); closeBar(true); Wisp.toast("Jumped to " + leaf(rows[i])); } }

    dlg.addEventListener("keydown", function (e) {
      if (e.key === "/" && e.target !== kin && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); openBar(); }
    });
    btn.addEventListener("click", openBar);
    kin.addEventListener("input", renderBar);
    kin.addEventListener("keydown", function (e) {
      if (e.key === "ArrowDown") { e.preventDefault(); setSel(sel + 1); }
      else if (e.key === "ArrowUp") { e.preventDefault(); setSel(sel - 1); }
      else if (e.key === "Enter") { e.preventDefault(); choose(sel); }
      else if (e.key === "Escape") { e.preventDefault(); closeBar(true); }
    });
    klist.addEventListener("mousedown", function (e) { e.preventDefault(); });
    klist.addEventListener("mousemove", function (e) { var r = e.target.closest(".kb-row"); if (r && +r.getAttribute("data-i") !== sel) setSel(+r.getAttribute("data-i")); });
    klist.addEventListener("click", function (e) { var r = e.target.closest(".kb-row"); if (r) choose(+r.getAttribute("data-i")); });
    kin.addEventListener("blur", function () { setTimeout(function () { if (!bar.hidden && document.activeElement !== kin) closeBar(false); }, 120); });
    go(cur);
  })();
})();
