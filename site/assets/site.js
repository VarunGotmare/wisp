/* Wisp launch site: shared helpers, scroll-in, shortcut strip and the speed race. No dependencies. */
(function () {
  "use strict";
  var reduce = window.matchMedia("(prefers-reduced-motion: reduce)");
  var Wisp = (window.Wisp = window.Wisp || {});
  Wisp.reduce = function () { return reduce.matches; };
  Wisp.$ = function (id) { return document.getElementById(id); };
  Wisp.isTouch = window.matchMedia("(hover: none)").matches;

  /* ---- Toast + clipboard ---------------------------------------------------- */
  var toastEl = Wisp.$("toast"), toastTimer = 0;
  Wisp.toast = function (msg, colour) {
    if (!toastEl) return;
    toastEl.textContent = "";
    var dot = document.createElement("i");
    if (colour) { dot.style.background = colour; toastEl.appendChild(dot); }
    toastEl.appendChild(document.createTextNode(msg));
    toastEl.classList.add("show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { toastEl.classList.remove("show"); }, 1900);
  };
  Wisp.copy = function (text) {
    function fallback() {
      var ta = document.createElement("textarea");
      ta.value = text; ta.setAttribute("readonly", ""); ta.style.cssText = "position:fixed;left:-999px;top:0;opacity:0";
      document.body.appendChild(ta); ta.select();
      try { document.execCommand("copy"); } catch (e) { /* ignore */ }
      ta.remove();
    }
    if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).catch(fallback);
    else fallback();
  };

  /* ---- Scroll-in ------------------------------------------------------------- */
  var revealEls = document.querySelectorAll("[data-reveal]");
  if ("IntersectionObserver" in window) {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) { if (en.isIntersecting) { en.target.classList.add("in"); io.unobserve(en.target); } });
    }, { rootMargin: "0px 0px -6% 0px", threshold: 0.06 });
    revealEls.forEach(function (el) { io.observe(el); });
  } else {
    revealEls.forEach(function (el) { el.classList.add("in"); });
  }

  /* ---- Shortcut strip: keys light up as you press them -------------------------- */
  var grid = Wisp.$("sc-grid");
  if (grid) {
    var cards = Array.prototype.slice.call(grid.querySelectorAll(".sc"));
    var down = {};
    var norm = function (e) {
      var k = e.key;
      if (k === " ") return "space";
      if (k === "Control") return "control";
      return k.length === 1 ? k.toLowerCase() : k.toLowerCase();
    };
    function matches(kbd) {
      return kbd.getAttribute("data-k").split("|").some(function (k) { return down[k]; });
    }
    function paint() {
      cards.forEach(function (card) {
        var kbds = card.querySelectorAll("kbd[data-k]"), all = true, any = false;
        kbds.forEach(function (kbd) {
          var on = matches(kbd);
          kbd.classList.toggle("lit", on);
          // Up and Down are alternatives: a combo needs only one of them.
          var alt = kbd.getAttribute("data-k") === "arrowdown";
          if (on) any = true;
          if (!on && !alt) all = false;
        });
        // Ctrl+Alt+(Up|Down): ignore Down when Up is lit.
        if (card.querySelector('kbd[data-k="arrowup"]')) {
          var up = down.arrowup || down.arrowdown;
          all = !!(down.control && down.alt && up);
        }
        card.classList.toggle("done", any && all);
      });
    }
    window.addEventListener("keydown", function (e) {
      down[norm(e)] = true;
      if (e.key === "Meta") down.meta = true;
      paint();
    });
    window.addEventListener("keyup", function (e) {
      var k = norm(e);
      delete down[k];
      if (e.key === "Meta") { down = {}; }
      if (e.key === "Alt" || e.key === "Shift" || e.key === "Control") { /* letters keep their own keyup */ }
      paint();
    });
    window.addEventListener("blur", function () { down = {}; paint(); });
    // Tap or click a card to play the combo (touch, and keys the browser never sees).
    cards.forEach(function (card) {
      card.addEventListener("click", function (e) {
        if (e.detail === 0) return; // keyboard-activated: the keys already lit it
        var kbds = card.querySelectorAll("kbd");
        card.classList.add("done");
        kbds.forEach(function (k, i) { setTimeout(function () { k.classList.add("lit"); }, reduce.matches ? 0 : i * 90); });
        setTimeout(function () {
          card.classList.remove("done");
          kbds.forEach(function (k) { k.classList.remove("lit"); });
        }, 900 + kbds.length * 90);
      });
    });
  }

  /* ---- Speed race ------------------------------------------------------------------ */
  var race = Wisp.$("race");
  if (race) {
    // Medians from docs/perf.md (ms): time until the window is on screen.
    var DATA = [
      { before: 22.6, after: 7.5 },   // launcher, hotkey
      { before: 20.2, after: 6.3 },   // tray flyout
      { before: 107, after: 3.5 }     // settings
    ];
    var SLOW = 30; // shown 30x slower
    var sel = 0, raf = 0;
    var bB = Wisp.$("lane-b"), bA = Wisp.$("lane-a"), vB = Wisp.$("val-b"), vA = Wisp.$("val-a"), note = Wisp.$("race-note"), go = Wisp.$("race-go");
    var segBtns = Array.prototype.slice.call(race.querySelectorAll(".seg button"));
    function fmtMs(n) { return (n >= 100 ? n.toFixed(0) : n.toFixed(1)) + " ms"; }
    function ratio(d) { var r = d.before / d.after; return r >= 10 ? String(Math.round(r)) : String(Math.round(r * 10) / 10).replace(/\.0$/, ""); }
    function show(d, tB, tA) {
      var max = d.before;
      bB.style.transform = "scaleX(" + Math.min(1, tB / max) + ")";
      bA.style.transform = "scaleX(" + Math.min(1, tA / max) + ")";
      vB.textContent = fmtMs(Math.min(tB, d.before));
      vA.textContent = fmtMs(Math.min(tA, d.after));
      vA.classList.toggle("done", tA >= d.after);
    }
    function finish(d) {
      show(d, d.before, d.after);
      note.innerHTML = "<b>" + ratio(d) + "×</b> quicker";
    }
    function run() {
      cancelAnimationFrame(raf);
      var d = DATA[sel];
      if (reduce.matches) { finish(d); return; }
      note.textContent = " ";
      var t0 = performance.now();
      (function step(now) {
        var t = (now - t0) / SLOW; // real milliseconds elapsed in the story
        show(d, t, t);
        if (t < d.before) raf = requestAnimationFrame(step); else finish(d);
      })(t0);
    }
    function pick(i, focus) {
      sel = i;
      segBtns.forEach(function (b, j) { b.setAttribute("aria-checked", String(j === i)); b.tabIndex = j === i ? 0 : -1; });
      if (focus) segBtns[i].focus();
      run();
    }
    segBtns.forEach(function (b, i) {
      b.tabIndex = i === 0 ? 0 : -1;
      b.addEventListener("click", function () { pick(i); });
      b.addEventListener("keydown", function (e) {
        var n = segBtns.length, j = -1;
        if (e.key === "ArrowRight" || e.key === "ArrowDown") j = (i + 1) % n;
        else if (e.key === "ArrowLeft" || e.key === "ArrowUp") j = (i + n - 1) % n;
        if (j >= 0) { e.preventDefault(); pick(j, true); }
      });
    });
    go.addEventListener("click", run);
    // Rest state, then race once when it scrolls into view.
    var d0 = DATA[0];
    show(d0, 0, 0); vB.textContent = fmtMs(d0.before); vA.textContent = fmtMs(d0.after);
    if ("IntersectionObserver" in window) {
      var ro = new IntersectionObserver(function (en) { if (en[0].isIntersecting) { ro.disconnect(); setTimeout(run, 350); } }, { threshold: 0.5 });
      ro.observe(race);
    } else { finish(d0); }
  }
})();
