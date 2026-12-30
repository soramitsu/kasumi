// The frame: which instance, identity and node, which page, and moving between them.

import * as api from "./api.js";
import * as d from "./dom.js";
import { h, icon, show } from "./dom.js";
import * as drafts from "./drafts.js";
import { number, supported } from "./json.js";
import * as views from "./views.js";

const PAGES = ["overview", "data", "collections", "access", "limits", "backups", "audit", "credentials", "operations"];
const main = document.querySelector("#page"), bar = document.querySelector("#bar"), nav = document.querySelector("#nav");
const remembered = (key, value) => value === undefined ? sessionStorage.getItem(`kasumi-console-${key}`) : sessionStorage.setItem(`kasumi-console-${key}`, value ?? "");

const session = {
  instances: [], instance: null, readOnly: false, identity: null, node: null, cache: {},
  identities(kind) {
    const all = this.instance.identities.filter((x) => !x.error);
    const exact = all.filter((x) => x.kind === kind);
    return exact.length ? exact : all.filter((x) => x.kind === "unknown");
  },
  target({ name, members, tenant, principal, incarnation, data, data_endpoint }) {
    const node = members.some((m) => m.node !== null && number(m.node) === number(this.node)) ? this.node : members[0]?.node ?? null;
    return { instance: this.instance.id, identity: name, node, tenant, principal, incarnation, data, data_endpoint, nodes: members.map((m) => m.node).filter((id) => id !== null) };
  },
  as(name) { return this.target(this.instance.identities.find((x) => x.name === name)); },
  control() {
    const [identity] = this.identities("control");
    if (!identity) throw Object.assign(new Error("this page needs a Control administrator. Open the installation's profiles directory, or its control.json"), { code: "NO_IDENTITY" });
    return this.target(identity);
  },
  tenant() {
    const list = this.identities("database");
    // The application identity comes first by name but cannot administer.
    const identity = list.find((x) => x.name === this.identity) ?? list.find((x) => x.name === "operator") ?? list[0];
    if (!identity) throw Object.assign(new Error("this page needs a tenant administrator. Open the installation's profiles directory, or its operator.json"), { code: "NO_IDENTITY" });
    return this.target(identity);
  },
  members() { return this.instance?.identities.flatMap((x) => x.members) ?? []; },
  key() { const t = this.tenant(); return `${t.instance}/${t.identity}`; },
  database() {
    const { tenant, incarnation } = this.tenant();
    if (!incarnation) throw Object.assign(new Error("an administrative client file does not name its database. Open a client profile instead"), { code: "UNSUPPORTED" });
    return { tenant, expected_incarnation: incarnation };
  },
  /** One schema read serves every page until something may have changed it. */
  async schema(fresh = false) {
    const key = this.key();
    if (fresh || !this.cache[key]) this.cache[key] = api.read(this.tenant(), "read_schema", { selection: "all" }).catch((error) => { delete this.cache[key]; throw error; });
    return this.cache[key];
  },
  settings() { return api.read(this.tenant(), "read_policy_limits", this.database()); },
  // A dialog left open would still be about the node it was opened for.
  useNode(node) { d.dismissAll(); this.node = node; this.reload(); },
  reload() { this.cache = {}; render(false); },
};

/** Swap content inside a view transition where the browser has one. */
function transition(swap) {
  if (!document.startViewTransition || d.still() || document.hidden) { swap(); return; }
  const move = document.startViewTransition(swap);
  // Hiding the tab cuts a transition short; the content has changed either way.
  for (const step of [move.ready, move.finished]) step.catch(() => {});
}

const route = () => { const [, page, argument] = location.hash.split("/"); return [PAGES.includes(page) ? page : "overview", argument && decodeURIComponent(argument)]; };
/** Replace what a page shows, leaving open what was open and in place what was scrolled. */
function refill(body, content) {
  const kept = (root, find) => root.flatMap((node) => [...(node.matches(find) ? [node] : []), ...node.querySelectorAll(find)]);
  const old = [...body.children], fresh = content.filter(Boolean), scrolled = kept(old, "pre, .table").map((node) => [node.scrollTop, node.scrollLeft]);
  const open = new Set(kept(old, "details[data-keep]").filter((node) => node.open).map((node) => node.dataset.keep));
  const focused = document.activeElement?.closest("details[data-keep] > summary")?.parentElement.dataset.keep;
  const details = kept(fresh, "details[data-keep]");
  for (const node of details) node.open = open.has(node.dataset.keep);
  body.classList.add("is-again");
  body.replaceChildren(...fresh);
  kept(fresh, "pre, .table").forEach((node, i) => { [node.scrollTop, node.scrollLeft] = scrolled[i] ?? [0, 0]; });
  details.find((node) => node.dataset.keep === focused)?.querySelector("summary").focus({ preventScroll: true });
}

let turn = 0, timer, shown;
async function render(moving = true) {
  const mine = ++turn, [name, argument] = route(), view = views[name];
  clearTimeout(timer);
  chrome();
  const body = h("div", { class: "stack" }, h("div", { class: "waiting", role: "status" }, h("i"), h("i"), h("i"), h("span", { class: "unseen" }, "Loading")));
  const refresh = h("button", { type: "button", class: "icon-button", "aria-label": "Reload", title: "Reload", onclick: () => session.reload() }, icon("refresh"));
  const { title = view.title, lede = view.lede, parent } = view.heading?.(argument) ?? {}, when = h("small", { class: "page__when" });
  const head = h("header", { class: "page__head" }, h("div", {}, parent && h("p", { class: "crumb" }, h("a", { href: `#/${name}` }, view.title), icon("next")), h("h1", { tabindex: "-1" }, title), h("p", {}, lede)),
    h("div", { class: "page__tools" }, when, refresh));
  const swap = () => {
    // A transition can call this late, after a newer page, or the same page for
    // another node, is already in place.
    if (mine !== turn) return;
    main.replaceChildren(head, body);
    nav.querySelectorAll("a").forEach((a) => a.toggleAttribute("aria-current", a.dataset.page === name));
    const current = nav.querySelector("[aria-current]");
    current.setAttribute("aria-current", "page");
    // On a phone the page list scrolls sideways.
    nav.parentElement.scrollTo({ left: current.offsetLeft - 90 });
    document.title = `${title} · Kasumi console`;
    if (moving) scrollTo(0, 0);
    // The heading tells a screen reader that the page changed. Tabs of one page do not move the focus.
    if (moving && shown !== undefined && shown !== name) head.querySelector("h1").focus({ preventScroll: true });
    shown = name;
  };
  if (moving) transition(swap); else swap();
  const load = async (again) => {
    try {
      const content = await view.load(session, argument);
      if (mine !== turn) return;
      if (again) refill(body, content); else show(body, content);
      when.textContent = `Updated ${new Date().toLocaleTimeString()}${view.every ? `, then every ${view.every / 1000} seconds` : ""}`;
      if (view.every) schedule(view.every);
    } catch (error) {
      if (mine !== turn) return;
      if (error.code === "CONSOLE_TOKEN") return welcome();
      if (!error.code) console.error(error);
      if (error.code === "UNREACHABLE") await views.withLeader(error.target, error);
      if (mine !== turn) return;
      show(body, views.explain(session, error, { again: () => render(false) }));
      if (view.every) schedule(view.every);
    }
  };
  // Only while someone is looking: each update writes an audit record.
  const schedule = (every) => { timer = setTimeout(() => document.hidden ? document.addEventListener("visibilitychange", () => mine === turn && schedule(0), { once: true }) : load(true), every); };
  await load(false);
}

function chrome() {
  const { instance, instances } = session;
  const tenants = session.identities("database");
  const nodes = [...new Map(session.members().filter((m) => m.node !== null).map((m) => [number(m.node), m])).values()];
  const [name, argument] = route(), view = views[name], [control] = session.identities("control");
  // Some pages use the Control administrator whatever tenant identity is chosen.
  const byControl = (view.uses?.(argument) ?? view.identity) === "control";
  let current; try { current = session.tenant().identity; } catch { current = undefined; }
  for (const link of nav.children) link.classList.toggle("is-unsaved", current !== undefined && drafts.has(`${session.key()}/${link.dataset.page}`));
  const pick = (label, options, value, change) => h("label", { class: "pick" }, h("span", {}, label), d.select(options, value, change));
  bar.replaceChildren(...[
    pick("Instance", [...instances.map((x) => [x.id, x.label]), ["+", "Open another…"]], instance.id, (id) => id === "+" ? (chrome(), open()) : (d.dismissAll(), use(instances.find((x) => x.id === id)), render(false))),
    byControl ? control && h("span", { class: "pick", title: "This page is about the whole instance, so it does not use a tenant identity." }, h("span", {}, "Identity"), h("b", {}, control.name))
      : tenants.length > 0 && pick("Tenant identity", tenants.map((x) => [x.name, x.tenant ? `${x.name} (${x.tenant})` : x.name]), current, (name) => { session.identity = name; remembered("identity", name); session.reload(); }),
    nodes.length > 1 && pick("Node", nodes.map((m) => [String(number(m.node)), `Node ${number(m.node)}`]), String(number(session.node ?? nodes[0].node)), (node) => session.useNode(Number(node))),
    h("span", { class: "spacer" }),
    session.readOnly && d.badge("off", "Read-only"),
    h("button", { type: "button", class: "button", onclick: history }, "Activity", tally),
  ].filter(Boolean));
}

/** How many changes this page sent, on the button that lists them. An uncertain one stands out until the list was opened. */
const tally = h("span", { class: "tally", hidden: true });
function recount() {
  const of = (outcome) => api.activity.filter((x) => x.outcome === outcome).length, running = of("running"), unknown = api.activity.filter((x) => x.outcome === "unknown" && !x.seen).length;
  tally.hidden = !api.activity.length;
  tally.className = `tally${unknown ? " tally--bad" : running ? " tally--wait" : ""}`;
  tally.textContent = running ? `${running} running` : unknown ? `${unknown} uncertain` : String(api.activity.length);
}
addEventListener("activity", recount);
addEventListener("drafts", () => session.instance && chrome());
addEventListener("beforeunload", (event) => { if (drafts.any()) event.preventDefault(); });

function history() {
  const names = { applied: ["good", "Applied"], not_applied: ["off", "Not applied"], unknown: ["bad", "May have been applied"], running: ["wait", "Running"] };
  for (const entry of api.activity) entry.seen = entry.outcome !== "running";
  recount();
  d.dialog("Changes from this page", () => d.table("Changes", [["Time"], ["Change"], ["Identity"], ["Result"], ["Took", "number"]],
    api.activity.map((x) => [d.time(x.at), x.operation.replaceAll("_", " "), x.identity, h("span", { title: x.error }, d.badge(...names[x.outcome])), x.took === undefined ? "—" : `${d.count(x.took)} ms`]),
    { empty: "No changes since you opened this page. The audit log has the full record." }), { wide: true });
}

function use(instance) {
  session.instance = instance; session.node = null; session.cache = {};
  remembered("instance", instance.path);
  document.body.classList.remove("is-closed");
}

/** Ask for a path until one opens. */
async function open() {
  const opened = await d.dialog("Open an instance", (close) => openForm(close));
  if (opened) { use(opened); render(); }
}
function openForm(done) {
  const path = h("input", { type: "text", class: "mono", required: true, autocomplete: "off", spellcheck: "false", placeholder: "/var/lib/kasumi" }), problem = h("div");
  const go = d.button("Open", null, { kind: "primary", type: "submit" });
  return h("form", { onsubmit: async (event) => {
    event.preventDefault(); go.classList.add("is-busy"); problem.replaceChildren();
    try {
      const { id } = await api.addInstance(path.value.trim());
      await refresh();
      done(session.instances.find((x) => x.id === id));
    } catch (error) { problem.replaceChildren(views.explain(session, error)); }
    finally { go.classList.remove("is-busy"); }
  } }, d.field("Path on this machine", path, "An installation directory, its profiles directory, one client profile, or an administrative client file."), problem, h("div", { class: "actions" }, go));
}

async function refresh() {
  const state = await api.state();
  session.instances = state.instances;
  session.readOnly = state.read_only;
  document.querySelector("#version").textContent = `Kasumi ${state.version}`;
}

function welcome(message) {
  document.body.classList.add("is-closed");
  bar.replaceChildren();
  main.replaceChildren(h("section", { class: "welcome" }, h("img", { src: "/icon.svg", alt: "", width: "190", height: "89" }), h("h1", {}, message ? "Open an instance" : "Open the console's own address"),
    message ? openForm((instance) => { use(instance); location.hash = "#/overview"; render(); })
      : h("p", {}, "This page needs the access token in the address that ", h("code", {}, "kasumi-console"), " printed when it started. Copy the whole address, including the part after ", h("code", {}, "#"), ".")));
}

async function start() {
  if (!supported) {
    main.replaceChildren(h("section", { class: "welcome" }, h("h1", {}, "This browser is too old"),
      h("p", {}, "Kasumi keeps the exact text of every number, and this browser would round some of them. Use a current version of Chrome, Edge, Firefox or Safari.")));
    return;
  }
  nav.replaceChildren(...PAGES.map((name) => h("a", { href: `#/${name}`, "data-page": name }, icon(name), h("span", {}, views[name].title))));
  if (!api.takeToken()) return welcome();
  try { await refresh(); } catch (error) { if (error.code === "CONSOLE_TOKEN") return welcome(); welcome(); main.append(views.explain(session, error)); return; }
  session.identity = remembered("identity");
  const instance = session.instances.find((x) => x.path === remembered("instance")) ?? session.instances[0];
  if (!instance) return welcome("open");
  use(instance);
  render();
}
addEventListener("hashchange", () => { d.dismissAll(); if (/^#[0-9a-f]{64}$/.test(location.hash)) return start(); if (session.instance) render(); });
start();
