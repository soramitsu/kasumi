// Landing-page set pieces: wind in the shimenawa, light on the sea, the commit
// simulation, the query answer and drawn icons. No dependencies. Loaded after
// site.js, which owns text and language (window.KasumiSite). Everything here is
// decoration or a simulation: without this file the page still reads in full.
(function () {
  "use strict";

  var win = window;
  var doc = document;
  var site = win.KasumiSite;
  if (!site || !doc.body.classList.contains("page-home")) return;

  function $(sel, ctx) { return (ctx || doc).querySelector(sel); }
  function $$(sel, ctx) { return Array.prototype.slice.call((ctx || doc).querySelectorAll(sel)); }
  function clamp(v, lo, hi) { return v < lo ? lo : v > hi ? hi : v; }
  var reduced = site.reduced;
  var mqReduce = win.matchMedia ? win.matchMedia("(prefers-reduced-motion: reduce)") : null;
  function onReduce(fn) { if (mqReduce && mqReduce.addEventListener) mqReduce.addEventListener("change", fn); }

  // Call fn(visible) as node enters and leaves the viewport or the tab hides.
  function whileVisible(node, fn) {
    var inView = false, last = null;
    function tell() {
      var now = inView && !doc.hidden && !reduced();
      if (now !== last) { last = now; fn(now); }
    }
    if ("IntersectionObserver" in win) {
      new IntersectionObserver(function (entries) { inView = entries[entries.length - 1].isIntersecting; tell(); }).observe(node);
    }
    doc.addEventListener("visibilitychange", tell);
    onReduce(tell);
  }
  function once(node, threshold, fn) {
    if (!("IntersectionObserver" in win)) { fn(); return; }
    var io = new IntersectionObserver(function (entries) {
      if (!entries.some(function (e) { return e.isIntersecting; })) return;
      io.disconnect();
      fn();
    }, { threshold: threshold });
    io.observe(node);
  }

  // ───────────── Wind ─────────────
  // Each paper streamer is a damped spring. Pointer and scroll speed push it.
  // The angle goes in the CSS `rotate` property, which adds to the idle sway
  // that the stylesheet animates through `transform`.
  function initWind() {
    var hero = $(".hero");
    var streamers = $$(".hero .shide").map(function (node, i) {
      return { node: node, angle: 0, speed: 0, stiff: 46 + i * 5, last: "" };
    });
    if (!hero || !streamers.length || !CSS.supports("rotate", "1deg")) return;
    var running = false, visible = false, before = 0, lastX = 0, lastT = 0, lastY = win.scrollY;

    function frame(now) {
      if (!running) return;
      var dt = Math.min((now - before) / 1000, 0.04);
      before = now;
      var energy = 0;
      streamers.forEach(function (s) {
        s.speed += (-s.stiff * s.angle - 3.1 * s.speed) * dt;
        s.angle = clamp(s.angle + s.speed * dt, -58, 58);
        energy += Math.abs(s.angle) + Math.abs(s.speed) * 0.1;
        var text = s.angle.toFixed(2) + "deg";
        if (text !== s.last) { s.node.style.rotate = text; s.last = text; }
      });
      if (energy < 0.15 || !visible) {
        running = false;
        streamers.forEach(function (s) { s.angle = s.speed = 0; s.node.style.rotate = ""; s.last = ""; });
        return;
      }
      win.requestAnimationFrame(frame);
    }
    function gust(force, x) {
      if (!visible) return;
      streamers.forEach(function (s, i) {
        var near = 1;
        if (x !== null) {
          var box = s.node.getBoundingClientRect();
          near = 0.25 + 0.95 * Math.exp(-Math.pow((x - box.left - box.width / 2) / 260, 2));
        }
        s.speed = clamp(s.speed + force * near * (1 - i * 0.05), -420, 420);
      });
      if (!running) { running = true; before = win.performance.now(); win.requestAnimationFrame(frame); }
    }
    hero.addEventListener("pointermove", function (event) {
      var now = event.timeStamp, dt = now - lastT;
      if (dt > 0 && dt < 120) gust(clamp(-(event.clientX - lastX) / dt * 26, -90, 90), event.clientX);
      lastX = event.clientX;
      lastT = now;
    }, { passive: true });
    win.addEventListener("scroll", function () {
      var y = win.scrollY;
      gust(clamp((y - lastY) * 0.5, -40, 40), null);
      lastY = y;
    }, { passive: true });
    whileVisible(hero, function (on) { visible = on; });
  }

  // ───────────── Light on the sea ─────────────
  // Rounded dashes, like the mist bands, that swell and thin out along the
  // path of the sun (or, in the closing scene, the moon).
  function initGlints() {
    $$("canvas[data-glints]").forEach(function (canvas) {
      var night = canvas.getAttribute("data-glints") === "night";
      var ctx = canvas.getContext("2d");
      if (!ctx) return;
      var w = 0, h = 0, running = false, marks = [];
      var center = parseFloat(win.getComputedStyle(canvas).getPropertyValue("--center")) || 0.5;

      function seed() {
        var box = canvas.getBoundingClientRect();
        var scale = Math.min(win.devicePixelRatio || 1, 1.5);
        // offsetWidth ignores the scene's camera transform.
        w = canvas.offsetWidth || box.width;
        h = canvas.offsetHeight || box.height;
        canvas.width = Math.max(1, Math.round(w * scale));
        canvas.height = Math.max(1, Math.round(h * scale));
        ctx.setTransform(scale, 0, 0, scale, 0, 0);
        marks = [];
        var rows = night ? 15 : 11;
        for (var r = 0; r < rows; r++) {
          var depth = (r + 0.6) / rows;
          var spread = w * (night ? 0.03 + depth * 0.11 : 0.05 + depth * 0.14);
          var count = 3 + Math.round(depth * 4);
          for (var i = 0; i < count; i++) {
            // Two uniform draws give a triangular fall-off from the centre.
            marks.push({
              x: w * center + (Math.random() - Math.random()) * spread,
              y: depth * depth * h * 0.92 + 3,
              size: (night ? 14 : 18) + depth * (night ? 54 : 66),
              thick: 1.4 + depth * 3.4,
              phase: Math.random() * 6.28,
              speed: 0.5 + Math.random() * 0.9,
              drift: 4 + depth * 12,
            });
          }
        }
      }
      function draw(time) {
        ctx.clearRect(0, 0, w, h);
        ctx.lineCap = "round";
        for (var i = 0; i < marks.length; i++) {
          var m = marks[i];
          var swell = 0.5 + 0.5 * Math.sin(time * m.speed + m.phase);
          var alpha = swell * swell * (night ? 0.75 : 0.95);
          if (alpha < 0.03) continue;
          var half = m.size * (0.25 + 0.75 * swell) / 2;
          var x = m.x + Math.sin(time * 0.35 + m.phase) * m.drift;
          ctx.strokeStyle = night ? "rgba(255,226,214," + alpha.toFixed(2) + ")" : "rgba(255,255,255," + alpha.toFixed(2) + ")";
          ctx.lineWidth = m.thick;
          ctx.beginPath();
          ctx.moveTo(x - half, m.y);
          ctx.lineTo(x + half, m.y);
          ctx.stroke();
        }
      }
      function frame(now) {
        if (!running) return;
        draw(now / 1000);
        win.requestAnimationFrame(frame);
      }
      function resize() { seed(); draw(2); }
      if ("ResizeObserver" in win) new ResizeObserver(resize).observe(canvas);
      else resize();
      whileVisible(canvas, function (on) {
        if (on && !running) { running = true; win.requestAnimationFrame(frame); }
        else if (!on) running = false;
      });
    });
  }

  // ───────────── Commit simulation ─────────────
  // It follows the documented contract: a batch applies as a whole at one
  // revision, every document it writes gets that revision as its version, and a
  // failed precondition is CONFLICT with nothing applied. A new attempt after
  // that is a new batch, so it reads again and takes a new key.
  function initLab() {
    var lab = $("[data-lab]");
    if (!lab) return;
    var go = $("[data-lab-go]", lab), goLabel = $("[data-lab-go-label]", lab);
    var race = $("[data-lab-race]", lab);
    var status = $("[data-lab-status]", lab);
    var expect = $("[data-lab-expect]", lab), key = $("[data-lab-key]", lab);
    var shelves = {}, ops = {};
    $$("[data-shelf]", lab).forEach(function (n) { shelves[n.getAttribute("data-shelf")] = n; });
    $$("[data-op]", lab).forEach(function (n) { ops[n.getAttribute("data-op")] = n; });
    var names = ["orders", "stock", "carts"];
    var FLIGHT = 760;
    var db, message, run = 0;

    function fresh() {
      return { revision: 127, count: 4, version: 18, expected: 18, read: 4, attempt: 1, state: "idle" };
    }
    function say(name, vars) {
      message = { key: "lab.s." + name, vars: vars };
      status.removeAttribute("data-i18n");
      site.write(status, site.text(message.key, vars));
    }
    function label(name) {
      goLabel.setAttribute("data-i18n", "lab." + name);
      site.write(goLabel, site.text("lab." + name));
    }
    function setState(state) {
      db.state = state;
      lab.setAttribute("data-state", state);
      // aria-disabled, not disabled: a button that is pressed must keep the focus.
      go.setAttribute("aria-disabled", String(state === "sending"));
      race.setAttribute("aria-disabled", String(state !== "idle"));
      label(state === "done" ? "again" : state === "conflict" ? "reread" : "commit");
    }
    function put(shelf, sel, value) {
      var node = $(sel, shelves[shelf]);
      if (node.textContent === String(value)) return;
      node.textContent = String(value);
      if (!reduced() && node.animate) {
        node.animate([{ transform: "translateY(-70%)", opacity: 0 }, { transform: "none", opacity: 1 }], { duration: 380, easing: "cubic-bezier(.2,.7,.2,1)" });
      }
    }
    function paint() {
      var done = db.state === "done";
      shelves.orders.classList.toggle("is-full", done);
      shelves.carts.classList.toggle("is-full", !done);
      put("orders", "[data-v]", db.revision);
      put("stock", "[data-v]", db.version);
      put("stock", "[data-count]", db.count);
      expect.textContent = String(db.expected);
      key.textContent = "checkout:order-1001" + (db.attempt > 1 ? ":" + db.attempt : "");
    }
    function flash(name, how) {
      var node = shelves[name];
      node.classList.remove("is-hit", "is-refused");
      void node.offsetWidth;
      node.classList.add(how);
    }
    function clearFlash() { names.forEach(function (n) { shelves[n].classList.remove("is-hit", "is-refused"); }); }

    // One packet per change flies to its collection. All of them land together.
    function fly(accepted) {
      if (reduced() || !lab.animate) return Promise.resolve();
      var home = lab.getBoundingClientRect();
      return Promise.all(names.map(function (name, i) {
        var from = $("code", ops[name]).getBoundingClientRect();
        var to = shelves[name].getBoundingClientRect();
        var packet = doc.createElement("span");
        packet.className = "packet packet--" + name;
        packet.setAttribute("aria-hidden", "true");
        packet.textContent = $("code", ops[name]).textContent;
        packet.style.left = (from.left - home.left) + "px";
        packet.style.top = (from.top - home.top) + "px";
        lab.appendChild(packet);
        var dx = to.left + to.width / 2 - from.left - packet.offsetWidth / 2;
        var dy = to.top + to.height / 2 - from.top - packet.offsetHeight / 2;
        var lift = -34 + i * 14;
        var path = [
          { transform: "translate(0,0) scale(1)", opacity: 0 },
          { transform: "translate(0,-6px) scale(1.06)", opacity: 1, offset: 0.14 },
          { transform: "translate(" + dx * 0.55 + "px," + (dy * 0.5 + lift) + "px) scale(1)", opacity: 1, offset: 0.58 },
          { transform: "translate(" + dx + "px," + dy + "px) scale(.92)", opacity: 1 },
        ];
        var flight = packet.animate(path, { duration: FLIGHT, easing: "cubic-bezier(.45,.05,.3,1)", fill: "forwards" });
        return flight.finished.then(function () {
          var end = accepted
            ? packet.animate([{ opacity: 1 }, { opacity: 0, transform: "translate(" + dx + "px," + dy + "px) scale(1.5)" }], { duration: 280, fill: "forwards" })
            : packet.animate([
              { transform: "translate(" + dx + "px," + dy + "px) scale(.92)", opacity: 1 },
              { transform: "translate(" + dx * 0.7 + "px," + (dy * 0.7 + 26) + "px) rotate(" + (i - 1) * 12 + "deg)", opacity: 0 },
            ], { duration: 520, delay: 120, easing: "ease-out", fill: "both" });
          end.finished.then(function () { packet.remove(); }, function () { packet.remove(); });
        });
      }));
    }

    function commit() {
      var accepted = db.version === db.expected, mine = ++run;
      setState("sending");
      say("sending");
      clearFlash();
      fly(accepted).then(function () {
        if (mine !== run) return;
        if (accepted) {
          db.revision += 1;
          db.version = db.revision;
          db.count = db.read - 1;
          setState("done");
          paint();
          names.forEach(function (n) { flash(n, "is-hit"); });
          say("done", { v: db.revision });
        } else {
          setState("conflict");
          flash("stock", "is-refused");
          say("conflict", { e: db.expected, v: db.version });
        }
      });
    }
    function otherCheckout() {
      db.revision += 1;
      db.version = db.revision;
      db.count -= 1;
      setState("raced");
      paint();
      clearFlash();
      flash("stock", "is-hit");
      say("raced", { v: db.version });
    }
    function reread() {
      db.expected = db.version;
      db.read = db.count;
      db.attempt += 1;
      setState("ready");
      clearFlash();
      paint();
      say("reread", { v: db.version });
    }
    function reset() {
      run++;
      db = fresh();
      clearFlash();
      setState("idle");
      paint();
      say("idle");
    }
    go.addEventListener("click", function () {
      if (db.state === "done") reset();
      else if (db.state === "conflict") reread();
      else if (db.state !== "sending") commit();
    });
    race.addEventListener("click", function () { if (db.state === "idle") otherCheckout(); });
    doc.addEventListener("kasumi:langchange", function () { site.write(status, site.text(message.key, message.vars)); });
    reset();
  }

  // ───────────── The query's answer: bars grow, sums count up ─────────────
  function initAnswer() {
    var box = $("[data-answer]");
    if (!box) return;
    if (reduced()) { box.classList.add("is-in"); return; }
    box.classList.add("is-waiting");
    once(box, 0.35, function () {
      box.classList.add("is-in");
      $$("[data-count-to]", box).forEach(function (cell, i) {
        var text = cell.textContent, total = Number(text.replace(/,/g, "")), start = 0;
        function step(now) {
          if (!start) start = now + i * 90;
          var p = clamp((now - start) / 1000, 0, 1);
          cell.textContent = p < 1 ? Math.round(total * (1 - Math.pow(1 - p, 3))).toLocaleString("en-US") : text;
          if (p < 1) win.requestAnimationFrame(step);
        }
        win.requestAnimationFrame(step);
      });
    });
  }

  // ───────────── Icons draw themselves; code prints line by line ─────────────
  function initDraw() {
    $$(".card__icon").forEach(function (svg) {
      $$("path, rect", svg).forEach(function (shape) { shape.setAttribute("pathLength", "1"); });
      svg.classList.add("draws");
    });
    if (reduced()) return;
    $$(".term, .codestack__front").forEach(function (figure) {
      var code = $("code", figure);
      var lines = code.textContent.split("\n").length;
      figure.style.setProperty("--lines", String(lines));
      figure.classList.add("prints");
      once(figure, 0.3, function () {
        figure.classList.add("is-printing");
        win.setTimeout(function () { figure.classList.remove("prints", "is-printing"); }, 200 + lines * 95 + 400);
      });
    });
  }

  // Loops outside the hero run only while they are on screen.
  function initLoops() {
    $$(".shield, .tools, .nightfall").forEach(function (node) {
      whileVisible(node, function (on) { node.classList.toggle("is-live", on); });
    });
  }

  initWind();
  initGlints();
  initLab();
  initAnswer();
  initDraw();
  initLoops();
})();
