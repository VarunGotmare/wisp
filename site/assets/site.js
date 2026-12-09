/* Kit launch site: scroll-in, count-up and the animated launcher. No dependencies. */
(function () {
  "use strict";
  var reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
  var $ = function (id) { return document.getElementById(id); };

  /* ---- Scroll-in + count-up ------------------------------------------------ */
  function fmt(n, dec) { return n.toFixed(dec); }
  function countUp(el) {
    var end = parseFloat(el.getAttribute("data-count")), dec = parseInt(el.getAttribute("data-dec") || "0", 10);
    if (reduce.matches) { el.textContent = fmt(end, dec); return; }
    var t0 = performance.now(), dur = 1300;
    el.textContent = fmt(0, dec);
    (function step(now) {
      var p = Math.min(1, (now - t0) / dur), e = 1 - Math.pow(1 - p, 4);
      el.textContent = fmt(end * e, dec);
      if (p < 1) requestAnimationFrame(step);
    })(t0);
  }
  function reveal(el) {
    el.classList.add("in");
    if (el.hasAttribute("data-count")) countUp(el);
    el.querySelectorAll("[data-count]").forEach(countUp);
  }
  var revealEls = document.querySelectorAll("[data-reveal], .speed-big b");
  if ("IntersectionObserver" in window) {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) { if (en.isIntersecting) { reveal(en.target); io.unobserve(en.target); } });
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.08 });
    revealEls.forEach(function (el) { io.observe(el); });
  } else {
    revealEls.forEach(reveal);
  }

  /* ---- Launcher mock ------------------------------------------------------- */
  var L = $("launcher");
  if (!L) return;
  var el = {
    scope: $("l-scope"), scopeIco: $("l-scope-ico"), scopeName: $("l-scope-name"), field: $("l-field"), typed: $("l-typed"),
    badge: $("l-badge"), hint: $("l-hint"), tabs: $("l-tabs"), body: $("l-body"), pane: $("l-pane"),
    status: $("l-status"), hints: $("l-hints"), toggle: $("mock-toggle")
  };
  function ic(n) { return '<svg class="ic" aria-hidden="true"><use href="#i-' + n + '"/></svg>'; }
  function key(t) { return '<span class="l-key">' + t + "</span>"; }
  function hint(keys, label, opt) { return '<span class="h' + (opt ? " opt" : "") + '">' + keys + label + "</span>"; }
  var ENTER = ic("arrow-elbow-down-left"), UP = ic("arrow-up"), DOWN = ic("arrow-down");

  var FILES = [
    ["folder", "Reports", "", "C:\\Users\\Public\\KitDemo\\files", "", ""],
    ["file", "<u>report</u>-draft.docx", "", "C:\\Users\\Public\\KitDemo\\files", "Alt 2", "DOCX"],
    ["file", "<u>report</u>-cover.fig", "", "C:\\Users\\Public\\KitDemo\\files\\Design", "Alt 3", "FIG"],
    ["file", "quarterly-<u>report</u>.xlsx", "", "C:\\Users\\Public\\KitDemo\\files", "Alt 4", "XLSX"],
    ["file-pdf", "annual-<u>report</u>-2025.pdf", "", "C:\\Users\\Public\\KitDemo\\files\\Reports", "Alt 5", "PDF"]
  ];
  var HINTS_FILES = hint(key(ENTER), "Open") + hint(key(UP) + key(DOWN), "Move") + hint(key("Tab"), "Tools", 1) + hint(key("Ctrl") + key("K"), "Actions", 1) + hint(key("Esc"), "Clear");
  var HINTS_COPY = hint(key(ENTER), "Copy") + hint(key("Tab"), "Tools", 1) + hint(key("Esc"), "Clear");
  var HINTS_COLOUR = hint(key(ENTER), "Copy") + hint(key(UP) + key(DOWN), "Format") + hint(key("Alt") + key("Ctrl") + key(ENTER), "Pick", 1) + hint(key("Esc"), "Back");

  function rowsHTML() {
    var h = '<div class="l-group">Files <b>5</b></div>';
    FILES.forEach(function (r) {
      h += '<div class="l-row"><span class="l-ico" style="color:var(--kit-cat-file)">' + ic(r[0]) + '</span><span class="l-name">' + r[1] +
        '</span><span class="l-path">' + r[3] + '</span><span class="l-meta"><span class="l-open">Open <span class="l-key">' + ENTER +
        '</span></span><span class="l-alt">' + r[4] + "</span><em>" + r[5] + "</em></span></div>";
    });
    return h;
  }
  var CALC = '<div class="l-calc"><div><div class="big dim">2^10</div><div class="cap">Expression</div></div>' + ic("arrow-right").replace('class="ic"', 'class="ic arrow"') +
    '<div><div class="big">1024</div><div class="cap"><i></i>Result</div></div></div>';
  var COLOUR = '<div class="l-color"><div class="l-swatch">#6FD69A</div><div class="l-fmt">' +
    '<div class="sel"><span>HEX</span><b>#6FD69A</b></div><div><span>RGB</span><b>rgb(111, 214, 154)</b></div>' +
    '<div><span>HSL</span><b>hsl(145, 56%, 64%)</b></div></div></div>';

  var SCENES = [
    { tab: "file", scope: ["file", "Files", "var(--kit-cat-file)"], query: "report", html: rowsHTML(), badge: "5", status: "Your folders · 8 files", hints: HINTS_FILES, kind: "rows" },
    { tab: "all", scope: null, query: "2^10", html: CALC, badge: "1", status: "1 result", hints: HINTS_COPY, kind: "calc" },
    { tab: "col", scope: ["eyedropper", "Colour", "var(--kit-cat-clipboard)"], query: "#6fd69a", html: COLOUR, badge: "", status: "Colour #6FD69A", hints: HINTS_COLOUR, kind: "colour" }
  ];

  /* A timer that stops counting while the animation is paused or off screen. */
  var paused = false, offscreen = false, visible = true, gen = 0;
  function active() { return !paused && !offscreen && visible; }
  function wait(ms, g) {
    return new Promise(function (res, rej) {
      var left = ms, last = performance.now();
      (function tick() {
        if (g !== gen) { rej("stop"); return; }
        var now = performance.now();
        if (active()) left -= now - last;
        last = now;
        if (left <= 0) res(); else setTimeout(tick, 40);
      })();
    });
  }

  function setTab(k) {
    el.tabs.querySelectorAll(".l-tab").forEach(function (t) { t.classList.toggle("on", t.getAttribute("data-tab") === k); });
  }
  function setScope(s) {
    if (!s) { el.scope.classList.remove("on"); return; }
    el.scopeIco.innerHTML = ic(s[0]); el.scopeIco.style.color = s[2]; el.scopeName.textContent = s[1]; el.scope.classList.add("on");
  }
  function setBadge(b) { el.badge.textContent = b; el.badge.classList.toggle("on", !!b); el.hint.classList.toggle("off", !!b || el.scope.classList.contains("on")); }
  function setText(t) { el.typed.textContent = t; el.field.classList.toggle("has-text", t.length > 0); }
  function reset() {
    setText(""); setScope(null); setTab("all"); setBadge(""); el.hint.classList.remove("off");
    el.body.classList.remove("open"); el.status.textContent = "Ready"; el.hints.innerHTML = "";
  }
  function pulseTab(k) {
    var t = el.tabs.querySelector('[data-tab="' + k + '"] small');
    if (t) { t.animate([{ color: "var(--kit-accent)", transform: "scale(1.5)" }, { color: "var(--kit-accent)", transform: "scale(1.5)", offset: .6 }, {}], { duration: 700 }); }
  }
  function rand(a, b) { return a + Math.random() * (b - a); }

  async function play(sc, g) {
    reset();
    await wait(1100, g);
    if (sc.tab !== "all") { pulseTab(sc.tab); await wait(350, g); setTab(sc.tab); setScope(sc.scope); el.hint.classList.add("off"); await wait(450, g); }
    for (var i = 1; i <= sc.query.length; i++) {
      setText(sc.query.slice(0, i));
      if (i === 1) { el.pane.innerHTML = sc.html; el.body.classList.add("open"); el.status.textContent = "Searching…"; }
      await wait(rand(70, 130), g);
    }
    setBadge(sc.badge); el.status.textContent = sc.status; el.hints.innerHTML = sc.hints;
    await wait(250, g);
    var items = el.pane.querySelectorAll(".l-row, .l-calc, .l-color");
    for (var j = 0; j < items.length; j++) { items[j].classList.add("in"); await wait(70, g); }
    if (sc.kind === "rows") {
      var rows = el.pane.querySelectorAll(".l-row");
      rows[0].classList.add("sel");
      await wait(1000, g);
      for (var k = 1; k <= 2; k++) { rows[k - 1].classList.remove("sel"); rows[k].classList.add("sel"); await wait(750, g); }
      await wait(1100, g);
    } else {
      await wait(2800, g);
    }
    // Esc: clear the query quickly, then close.
    for (var n = sc.query.length - 1; n >= 0; n--) { setText(sc.query.slice(0, n)); await wait(28, g); }
    el.body.classList.remove("open");
    await wait(500, g);
  }

  async function loop(g) {
    try { for (var i = 0; ; i = (i + 1) % SCENES.length) await play(SCENES[i], g); } catch (e) { if (e !== "stop") throw e; }
  }
  function showStatic() {
    gen++; var s = SCENES[0];
    setScope(s.scope); setTab(s.tab); setText(s.query); el.pane.innerHTML = s.html; el.body.classList.add("open");
    el.pane.querySelectorAll(".l-row").forEach(function (r, i) { r.classList.add("in"); if (i === 0) r.classList.add("sel"); });
    setBadge(s.badge); el.status.textContent = s.status; el.hints.innerHTML = s.hints;
  }
  function start() {
    if (reduce.matches) { el.toggle.hidden = true; showStatic(); return; }
    el.toggle.hidden = false; var g = ++gen; loop(g);
  }

  el.toggle.addEventListener("click", function () {
    paused = !paused;
    el.toggle.setAttribute("aria-pressed", String(paused));
    el.toggle.querySelector("span").textContent = paused ? "Play animation" : "Pause animation";
    el.toggle.querySelector("use").setAttribute("href", paused ? "#i-play" : "#i-pause");
  });
  if ("IntersectionObserver" in window) {
    new IntersectionObserver(function (e) { offscreen = !e[0].isIntersecting; }, { threshold: 0.1 }).observe(L);
  }
  document.addEventListener("visibilitychange", function () { visible = !document.hidden; });
  (reduce.addEventListener ? reduce.addEventListener.bind(reduce, "change") : reduce.addListener.bind(reduce))(start);
  start();
})();
