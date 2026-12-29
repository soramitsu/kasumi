// Small DOM helpers. Text always goes in as text, never as HTML.

import { diff, isRaw, print } from "./json.js";

const SVG = "http://www.w3.org/2000/svg";
const quiet = matchMedia("(prefers-reduced-motion: reduce)");
export const still = () => quiet.matches;

function fill(node, attributes, children) {
  for (const [name, value] of Object.entries(attributes ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith("on")) node.addEventListener(name.slice(2), value);
    else if (name === "style") for (const [property, v] of Object.entries(value)) node.style.setProperty(property, v);
    else if (name in node && typeof value !== "string" && !(node instanceof SVGElement)) node[name] = value;
    else node.setAttribute(name, value === true ? "" : value);
  }
  node.append(...children.flat(Infinity).filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}
export const h = (tag, attributes, ...children) => fill(document.createElement(tag), attributes, children);
export const s = (tag, attributes, ...children) => fill(document.createElementNS(SVG, tag), attributes, children);

/** Replace `node`'s children; new ones arrive one after another. */
export function show(node, ...children) {
  const list = children.flat(Infinity).filter(Boolean);
  list.forEach((child, index) => {
    if (child instanceof HTMLElement) { child.classList.add("arrive"); child.style.setProperty("--i", Math.min(index, 10)); }
  });
  node.replaceChildren(...list);
  return node;
}

const ICONS = {
  overview: "M4 17a8 8 0 0 1 16 0M12 9V5M5.6 10.6 3.5 8.5M18.4 10.6l2.1-2.1M2 21h20",
  data: "M4 5h16v14H4zM4 10h16M10 10v9",
  collections: "M12 3 3 8l9 5 9-5zM3 12.5l9 5 9-5M3 17l9 5 9-5",
  access: "M12 3 5 6v5c0 5 3 8 7 10 4-2 7-5 7-10V6zM9 12l2 2 4-4",
  limits: "M4 7h10M18 7h2M4 17h2M10 17h10M16 4.5v5M8 14.5v5",
  backups: "M4 7c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 7v10c0 1.7 3.6 3 8 3s8-1.3 8-3V7M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3",
  audit: "M6 3h9l4 4v14H6zM9 11h7M9 15h7M9 7h3",
  credentials: "M8 15a4 4 0 1 1 3.5-6H21v4h-3v3h-3v-3h-3.5A4 4 0 0 1 8 15zM8 11h.01",
  operations: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM12 2v3M12 19v3M4.9 4.9 7 7M17 17l2.1 2.1M2 12h3M19 12h3M4.9 19.1 7 17M17 7l2.1-2.1",
  good: "m5 12.5 4.5 4.5L19 7.5",
  bad: "M12 8v5M12 16.5h.01M12 3 2.5 20h19z",
  wait: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z",
  close: "M6 6l12 12M18 6 6 18",
  refresh: "M20 11a8 8 0 0 0-14.3-4L4 9M4 4v5h5M4 13a8 8 0 0 0 14.3 4l1.7-2M20 20v-5h-5",
  add: "M12 5v14M5 12h14",
  next: "m9 5 7 7-7 7",
  copy: "M9 9h11v11H9zM5 15H4V4h11v1",
};
export const icon = (name) => s("svg", { class: "icon", viewBox: "0 0 24 24", "aria-hidden": "true" }, s("path", { d: ICONS[name] }));

export const button = (label, onclick, { kind = "plain", mark, ...rest } = {}) =>
  h("button", { type: "button", class: `button button--${kind}`, onclick, ...rest }, mark && icon(mark), label);

export const badge = (state, label) => h("span", { class: `badge badge--${state}` }, icon(state === "off" ? "wait" : state), label);
export const code = (value) => h("code", {}, value);

function copier(value, label) {
  const node = h("button", { type: "button", class: "icon-button icon-button--small", "aria-label": label, title: label, onclick: async () => {
    try { await navigator.clipboard.writeText(value); } catch { return toast("bad", "The browser did not allow copying."); }
    node.replaceChildren(icon("good")); node.setAttribute("aria-label", "Copied");
    setTimeout(() => { node.replaceChildren(icon("copy")); node.setAttribute("aria-label", label); }, 1500);
  } }, icon("copy"));
  return node;
}
/** An identifier with a button that copies it. */
export const ident = (value, name = "ID") => h("span", { class: "id" }, code(value), copier(value, `Copy the ${name}`));

export function field(label, input, hint) {
  const id = `f${crypto.randomUUID()}`;
  input.id = id;
  const note = hint && h("small", { id: `${id}n` }, hint);
  if (note) input.setAttribute("aria-describedby", note.id);
  return h("div", { class: "field" }, h("label", { for: id }, label), input, note);
}

export const select = (options, value, onchange) =>
  h("select", { onchange: (event) => onchange?.(event.target.value) },
    options.map(([key, label]) => h("option", { value: key, selected: key === value }, label ?? key)));

export function toggle(label, checked, onchange, disabled = false) {
  return h("label", { class: "toggle" },
    h("input", { type: "checkbox", role: "switch", checked, disabled, onchange: (event) => onchange?.(event.target.checked) }),
    h("span", { class: "toggle__track", "aria-hidden": "true" }), h("span", {}, label));
}

/**
 * `columns` are [label, class, {sorted, sort}]. `open(index)` makes a row a way
 * in; `linked` says that its cells already hold a button for the keyboard.
 */
export function table(caption, columns, rows, { empty = "Nothing here yet.", open, linked } = {}) {
  const head = h("tr", {}, columns.map(([label, kind, by]) => h("th", { scope: "col", class: kind, "aria-sort": by?.sorted },
    by ? h("button", { type: "button", class: "sort", title: `Sort by ${label}`, onclick: by.sort }, label) : label)));
  const body = rows.map((cells, index) => h("tr", { class: open && "is-link", tabindex: open && !linked && "0",
    onclick: open && ((event) => event.target.closest("a, button, input") || open(index)),
    // Unless the key is used up here, it goes on to press the button the dialog focuses.
    onkeydown: open && ((event) => { if (event.key === "Enter" && event.target === event.currentTarget) { event.preventDefault(); open(index); } }) },
    cells.map((cell, column) => h("td", { class: columns[column][1] }, cell))));
  return h("div", { class: "table", tabindex: "0", role: "region", "aria-label": caption },
    h("table", {}, h("caption", { class: "unseen" }, caption), h("thead", {}, head), h("tbody", {}, body)),
    !rows.length && h("p", { class: "empty" }, empty));
}

/** Pretty JSON with its tokens coloured. */
export function json(value) {
  const source = typeof value === "string" ? value : print(value);
  const token = /("(?:\\.|[^"\\])*")(\s*:)?|\b(true|false|null)\b|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g;
  const out = h("code"); let last = 0;
  for (const match of source.matchAll(token)) {
    out.append(source.slice(last, match.index));
    const kind = match[1] ? (match[2] ? "key" : "string") : match[3] ? "word" : "number";
    out.append(h("span", { class: `j-${kind}` }, match[1] ?? match[0]), match[2] ?? "");
    last = match.index + match[0].length;
  }
  out.append(source.slice(last));
  return h("div", { class: "json-box" }, h("pre", { class: "json", tabindex: "0" }, out), copier(source, "Copy the JSON"));
}

/** A changed value as marked lines, with long unchanged stretches folded. */
export function changes(before, after) {
  const lines = diff(typeof before === "string" ? before : print(before), typeof after === "string" ? after : print(after));
  const near = lines.map(([mark], i) => mark !== " " || lines.slice(Math.max(0, i - 2), i + 3).some(([m]) => m !== " "));
  const out = h("code"); let folded = false;
  lines.forEach(([mark, line], i) => {
    if (near[i]) { out.append(h("span", { class: `d${mark === "+" ? "-add" : mark === "-" ? "-cut" : ""}` }, `${mark} ${line}\n`)); folded = false; }
    else if (!folded) { out.append(h("span", { class: "d-fold" }, "  …\n")); folded = true; }
  });
  return h("pre", { class: "json diff", tabindex: "0", "aria-label": "Changes" }, out);
}

const UNITS = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
export function bytes(value) {
  if (!Number.isFinite(value)) return "unknown";
  let unit = 0, size = Math.abs(value);
  while (size >= 1024 && unit < UNITS.length - 1) { size /= 1024; unit++; }
  return `${value < 0 ? "−" : ""}${size.toLocaleString("en", { maximumFractionDigits: unit && size < 100 ? 1 : 0 })} ${UNITS[unit]}`;
}
export const count = (value) => Number.isFinite(value) ? value.toLocaleString("en") : "unknown";
export const plain = (value) => isRaw(value) ? value.rawJSON : value === null || value === undefined ? "—" : String(value);
const dateTime = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "medium" });
export function time(ms) {
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? date.toString() : dateTime.format(date);
}
export function until(ms) {
  const minutes = Math.round((ms - Date.now()) / 6e4), format = new Intl.RelativeTimeFormat("en", { numeric: "auto" });
  return Math.abs(minutes) < 90 ? format.format(minutes, "minute") : Math.abs(minutes) < 2880 ? format.format(Math.round(minutes / 60), "hour") : format.format(Math.round(minutes / 1440), "day");
}

/** Roll a figure from what it shows to `value`. */
export function roll(node, value, format = count) {
  const from = node.rolled ?? 0;
  node.rolled = value;
  if (still() || document.hidden || !Number.isFinite(value) || from === value) { node.textContent = format(value); return; }
  const start = performance.now();
  const step = (now) => {
    if (node.rolled !== value) return;
    const t = Math.min(1, Math.max(0, (now - start) / 700));
    node.textContent = format(t === 1 ? value : Math.round(from + (value - from) * (1 - (1 - t) ** 4)));
    if (t < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

export function toast(state, message) {
  const leave = () => { node.classList.add("is-leaving"); setTimeout(() => node.remove(), 400); };
  const node = h("div", { class: `toast toast--${state}` }, icon(state), h("p", {}, message),
    h("button", { type: "button", class: "icon-button icon-button--small", "aria-label": "Dismiss", onclick: leave }, icon("close")));
  document.querySelector("#toasts").append(node);
  // Bad news waits until somebody has read it.
  if (state !== "bad") setTimeout(leave, 6000);
}

/** Close a dialog unless it is sending a change. Says whether it closed. */
function dismiss(node) {
  if (!node.dispatchEvent(new Event("cancel", { cancelable: true }))) return false;
  node.close();
  return true;
}
/** Dialogs belong to the page under them, so they go when it does. */
export function dismissAll() { [...document.querySelectorAll("dialog[open]")].reverse().every(dismiss); }

/** A modal panel. `build(close)` returns its content; resolves with `close`'s value. */
export function dialog(title, build, { wide = false } = {}) {
  return new Promise((resolve) => {
    let result;
    const close = (value) => { result = value; node.close(); };
    const id = `d${crypto.randomUUID()}`;
    const node = h("dialog", { class: wide ? "dialog dialog--wide" : "dialog", "aria-labelledby": id },
      h("header", { class: "dialog__head" }, h("h2", { id }, title),
        h("button", { type: "button", class: "icon-button", "aria-label": "Close", onclick: () => dismiss(node) }, icon("close"))));
    node.append(...[build(close, node)].flat());
    node.addEventListener("close", () => { resolve(result); setTimeout(() => node.remove(), 350); });
    document.body.append(node);
    node.showModal();
  });
}
