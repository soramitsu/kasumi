// One-series line charts and meters.

import { h, s } from "./dom.js";

const W = 640, H = 190, LEFT = 8, RIGHT = 72, TOP = 16, BOTTOM = 26;
const clock = (ms) => new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });

/** `points` is [[ms, value]]; `ceiling` draws a labelled limit line. */
export function line(title, points, { format, ceiling, ceilingLabel = "limit" }) {
  const known = points.filter(([, value]) => Number.isFinite(value));
  const figure = h("figure", { class: "chart" }, h("figcaption", {}, title));
  if (known.length < 2) {
    figure.append(h("p", { class: "empty" }, "The line starts at the second reading."));
    return figure;
  }
  const values = known.map(([, value]) => value);
  const low = Math.min(...values), high = Math.max(...values);
  // The limit shares the axis only when it is near enough to keep the line readable.
  const limit = Number.isFinite(ceiling) && ceiling <= high * 4 ? ceiling : NaN;
  const top = Math.max(high, limit || 0), pad = (top - low) * 0.12 || Math.max(1, Math.abs(high) * 0.05);
  const min = Math.max(0, low - pad), max = top + pad;
  const [first] = known[0], [last] = known.at(-1);
  const x = (ms) => LEFT + ((ms - first) / (last - first || 1)) * (W - LEFT - RIGHT);
  const y = (value) => TOP + (1 - (value - min) / (max - min)) * (H - TOP - BOTTOM);
  const path = known.map(([ms, value], i) => `${i ? "L" : "M"}${x(ms).toFixed(1)} ${y(value).toFixed(1)}`).join("");
  const base = H - BOTTOM, end = known.at(-1);
  const cross = s("line", { class: "chart__cross", y1: TOP, y2: base });
  const dot = s("circle", { class: "chart__dot chart__dot--here", r: 4.5 });
  const tip = h("div", { class: "chart__tip", hidden: true });
  const svg = s("svg", { viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": `${title}: ${format(end[1])} at ${clock(end[0])}, from ${format(low)} to ${format(high)}` },
    [min, (min + max) / 2, max].map((value) => s("line", { class: "chart__grid", x1: LEFT, x2: W - RIGHT, y1: y(value), y2: y(value) })),
    [[first, "start"], [last, "end"]].map(([ms, anchor]) => s("text", { class: "chart__label", x: x(ms), y: H - 8, "text-anchor": anchor }, clock(ms))),
    Number.isFinite(limit) && [
      s("line", { class: "chart__limit", x1: LEFT, x2: W - RIGHT, y1: y(limit), y2: y(limit) }),
      s("text", { class: "chart__label", x: W - RIGHT + 6, y: y(limit) + 4 }, ceilingLabel)],
    s("path", { class: "chart__area", d: `${path}L${x(last).toFixed(1)} ${base}L${LEFT} ${base}Z` }),
    s("path", { class: "chart__line", d: path, pathLength: 1 }),
    s("circle", { class: "chart__dot", r: 4.5, cx: x(end[0]), cy: y(end[1]) }),
    s("text", { class: "chart__value", x: W - RIGHT + 9, y: y(end[1]) + 4 + (Math.abs(y(end[1]) - y(limit)) < 14 ? 14 : 0) }, format(end[1])),
    cross, dot);
  const plot = h("div", { class: "chart__plot" }, svg, tip);
  plot.addEventListener("pointermove", (event) => {
    const box = svg.getBoundingClientRect(), at = ((event.clientX - box.left) / box.width) * W;
    const [ms, value] = known.reduce((best, point) => Math.abs(x(point[0]) - at) < Math.abs(x(best[0]) - at) ? point : best);
    for (const [node, names] of [[cross, ["x1", "x2"]], [dot, ["cx"]]]) names.forEach((name) => node.setAttribute(name, x(ms)));
    dot.setAttribute("cy", y(value));
    tip.hidden = false;
    svg.classList.add("is-read");
    tip.replaceChildren(h("b", {}, format(value)), ` ${clock(ms)}`);
    tip.style.setProperty("--x", `${Math.min(80, Math.max(12, (x(ms) / W) * 100))}%`);
    tip.style.setProperty("--y", `${(y(value) / H) * 100}%`);
  });
  plot.addEventListener("pointerleave", () => { tip.hidden = true; svg.classList.remove("is-read"); });
  figure.append(plot, h("details", { class: "chart__table" }, h("summary", {}, "Values"),
    h("table", {}, known.slice(-20).reverse().map(([ms, value]) => h("tr", {}, h("th", { scope: "row" }, clock(ms)), h("td", { class: "number" }, format(value)))))));
  return figure;
}

/** A used/limit bar. Turns to a warning at 80% and critical at 95%, in words too. */
export function meter(label, used, limit, format) {
  const share = limit > 0 && Number.isFinite(used) ? Math.min(1, Math.max(0, used / limit)) : NaN;
  const state = share >= 0.95 ? "critical" : share >= 0.8 ? "warning" : "normal";
  const percent = Number.isFinite(share) ? `${(share * 100).toLocaleString("en", { maximumFractionDigits: share < 0.1 ? 1 : 0 })}%` : "unknown";
  return h("div", { class: `meter meter--${state}` },
    h("div", { class: "meter__head" }, h("span", {}, label), h("b", {}, state === "normal" ? percent : `${percent}, ${state === "critical" ? "almost full" : "filling up"}`)),
    h("div", { class: "meter__track", role: "meter", "aria-label": label, "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": Number.isFinite(share) ? String(Math.round(share * 100)) : undefined, "aria-valuetext": percent },
      h("span", { class: "meter__fill", style: { "--share": Number.isFinite(share) ? share : 0 } })),
    h("small", {}, `${format(used)} of ${format(limit)}`));
}
