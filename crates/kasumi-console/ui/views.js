// One function per page. Each gets the session and returns the page's content.

import { read, write } from "./api.js";
import { line, meter } from "./charts.js";
import * as d from "./dom.js";
import { h, button, badge, code, field, ident, table, json, changes, bytes, count, plain, roll, show } from "./dom.js";
import { draft, keep } from "./drafts.js";
import { OPERATORS, bare, fieldsOf, fromRows, many, pointer, toRows } from "./filter.js";
import { canonical, copy, number, parse, print, text } from "./json.js";
import { COMMANDS, backupLeaders, commandLeader, elsewhere, sessionActions, survivor } from "./leaders.js";
import { concerns, FIXED, level, limitChanges, limitProblems, losesAdmin, MOST, parseSize, percent, policyChanges, policyProblem, sizeText } from "./review.js";

const mono = (attributes) => h("input", { type: "text", class: "mono", autocomplete: "off", spellcheck: "false", ...attributes });
const panel = (title, ...content) => h("section", { class: "panel" }, title && h("h2", {}, title), ...content);
const actions = (...buttons) => h("div", { class: "actions" }, ...buttons);
const facts = (...rows) => h("dl", { class: "facts" }, rows.filter(Boolean).map(([term, value]) => h("div", {}, h("dt", {}, term), h("dd", {}, value))));
const note = (...content) => h("p", { class: "note" }, ...content);

function editor(value, { rows = 14, label } = {}) {
  const area = h("textarea", { class: "mono", rows: String(rows), spellcheck: "false", "aria-label": label });
  const problem = h("p", { class: "problem", role: "alert" });
  area.value = typeof value === "string" ? value : print(value);
  const check = () => {
    try { const parsed = parse(area.value); problem.textContent = ""; area.removeAttribute("aria-invalid"); return parsed; }
    catch (error) { problem.textContent = `Not valid JSON: ${error.message}`; area.setAttribute("aria-invalid", "true"); return undefined; }
  };
  area.addEventListener("input", check);
  area.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey) {
      const indent = /^[ ]*/.exec(area.value.slice(0, area.selectionStart).split("\n").at(-1))[0];
      if (indent) { event.preventDefault(); area.setRangeText(`\n${indent}`, area.selectionStart, area.selectionEnd, "end"); check(); }
    }
  });
  return { node: h("div", { class: "editor" }, area, problem), area, value: check };
}

// Asking again cannot help with these.
const SETTLED = new Set(["FORBIDDEN", "NO_IDENTITY", "UNSUPPORTED", "NOT_FOUND", "CONSOLE_TOKEN"]);
/**
 * `known` replaces the general advice for an uncertain outcome and for where to
 * go next. `again` repeats a read that failed. `reason` replaces the hint where
 * another node could not help.
 */
export function explain(session, error, { known, again, reason } = {}) {
  const leader = known || reason ? undefined : elsewhere(session.members(), error.leader, error.node);
  const hint = reason ?? {
    FORBIDDEN: "Choose another identity at the top of the page if you have one with this permission.",
    CONSOLE_TOKEN: "",
    CONTROL_QUORUM: leader ? "Only the node that leads Control can confirm a Control administrator. That another node refuses does not mean that it is in trouble."
      : "Control could not confirm this identity with most of its nodes. Check that enough of them are running. During an election this passes by itself.",
    SEALED: /suspended/.test(error.message) && ["Resume it on the ", h("a", { href: "#/operations" }, "Operations page"), " when it should work again."],
    UNAVAILABLE: leader ? `Only the node that leads can answer this, and node ${leader.node} leads now.`
      : /quorum/.test(error.message) && "The node could not confirm this with most of the group's nodes. During an election this passes by itself. If it stays, check that enough of them are running.",
    UNREACHABLE: leader ? `Node ${error.node} does not answer, and node ${leader.node} leads now.` : "Check that the instance is running and that this identity's certificate and token are current.",
  }[error.code];
  return h("div", { class: `failure${error.outcome === "unknown" ? " failure--unknown" : ""}`, role: "alert" }, d.icon("bad"),
    h("div", {}, h("p", {}, h("b", {}, code(error.code ?? "ERROR")), ` ${error.message}`),
      error.outcome === "unknown" && (known ?? h("p", {}, "This change may have been applied. Reload the page and check before you try again.")),
      error.outcome === "not_applied" && h("p", {}, "Nothing was changed."),
      hint && h("p", {}, hint),
      h("div", { class: "actions" }, leader && button(`Switch to node ${leader.node}`, () => session.useNode(leader.node)),
        again && !SETTLED.has(error.code) && button("Try again", again))));
}

/**
 * The bar of a page with unsaved edits. It says how many there are, or what
 * stops them from being saved.
 */
function saver(review, discard) {
  const words = h("span", { role: "status" }), go = button("Review changes", review, { kind: "primary" });
  const node = h("div", { class: "saver", hidden: true }, words, button("Discard", discard), go);
  return { node, say(changed, problem) {
    node.hidden = !changed && !problem;
    go.disabled = Boolean(problem);
    words.textContent = problem ?? `${count(changed)} unsaved ${changed === 1 ? "change" : "changes"}`;
  } };
}

/**
 * The unsaved edit of `current` under `key`. An edit of an older version is not
 * offered: saving it would undo what somebody else changed since.
 */
function edited(key, current) {
  const base = canonical(current), found = draft(key);
  // A save whose answer was lost may have been applied. Then nothing is unsaved.
  const landed = found && canonical(found.value) === base, stale = found && !landed && found.base !== base ? found : undefined;
  if (stale || landed) keep(key, undefined);
  const value = found && !stale && !landed ? found.value : copy(current);
  return { value, stale, store: () => keep(key, canonical(value) === base ? undefined : { base, was: current, value }) };
}
const outdated = (what, list) => h("div", { class: "failure", role: "status" }, d.icon("wait"), h("div", {}, h("p", {}, h("b", {}, `Somebody else changed ${what}.`), " Your unsaved edits were made on the older version, so they are not in the page any more. They were:"), list));
const exactly = (before, after) => h("details", {}, h("summary", {}, "The same change as JSON"), changes(before, after));

/**
 * A node that does not lead the group in question often says no more than that
 * the outcome is uncertain. Ask it who does lead, so the page can offer that node.
 * The answer itself names the tenant's leader at most; `leads` picks another one.
 * A node that does not answer cannot say it, so then the others are asked.
 */
export async function withLeader(target, error, leads) {
  if (error.asked) return error;
  const leaderOf = (status) => (leads ? leads(status) : status.leader);
  if (error.code === "UNREACHABLE") {
    error.asked = true;
    error.leader = await survivor(target?.nodes ?? [], target?.node, async (node) => leaderOf(await read({ ...target, node }, "status")));
    return error;
  }
  if (!["CONTROL_QUORUM", "UNAVAILABLE", "UNKNOWN_OUTCOME"].includes(error.code) || (!leads && (error.leader ?? null) !== null)) return error;
  error.asked = true;
  error.leader = null;
  try { error.leader = leaderOf(await read(target, "status")); } catch { /* no node to offer */ }
  return error;
}

/** Read what only the leader of a group may answer. */
const readLed = (target, operation, input) => read(target, operation, input).catch(async (error) => { throw await withLeader(target, error); });

/**
 * Show what will change, then do it. `confirm` is text the operator must type.
 * Resolves with the result, or undefined if nothing was applied.
 *
 * `resolve` is for a change that Kasumi answers with its first outcome when it
 * is sent again. After an uncertain answer it reads and returns what is known.
 * `leads` picks the leader it needs from a status, if not the leader of its group.
 */
function change(session, { title, body, label = "Apply", danger = false, confirm, target, operation, input, wide, slow, sent, summary, resolve, leads }) {
  return d.dialog(title, (close, node) => {
    const problem = h("div"), typed = confirm && mono({ "aria-label": `Type ${confirm} to confirm` });
    const go = button(label, null, { kind: danger ? "danger" : "primary", type: "submit" });
    if (session.readOnly) go.disabled = true;
    const cancel = button("Cancel", () => close());
    const form = h("form", { onsubmit: async (event) => {
      event.preventDefault();
      if (typed && typed.value !== confirm) { typed.setAttribute("aria-invalid", "true"); typed.focus(); return; }
      go.disabled = cancel.disabled = true; go.classList.add("is-busy"); problem.replaceChildren();
      const hold = (e) => e.preventDefault();
      node.addEventListener("cancel", hold);
      try {
        sent?.();
        const result = await write(target ?? session.tenant(), operation, typeof input === "function" ? input() : input);
        d.toast(...(summary?.(result) ?? ["good", `${title}: done${result?.revision !== undefined ? ` at revision ${plain(result.revision)}` : ""}.`]));
        close(result ?? null);
      } catch (error) {
        await withLeader(target ?? session.tenant(), error, leads);
        const unknown = error.outcome === "unknown", known = unknown && resolve ? await resolve() : undefined;
        problem.replaceChildren(explain(session, error, { known }));
        // A browser can still force a dialog shut; the outcome must be seen.
        if (!node.open) d.dialog(title, () => explain(session, error, { known }));
        // An uncertain change must not be sent again from here without a look.
        if (!unknown || known) go.disabled = false;
      } finally { cancel.disabled = false; go.classList.remove("is-busy"); node.removeEventListener("cancel", hold); }
    } }, body, slow && note(slow), typed && field(["Type ", code(confirm), " to confirm"], typed), problem,
      session.readOnly && note("This console is read-only."),
      h("div", { class: "actions actions--end" }, cancel, go));
    return form;
  }, { wide });
}

// ───────── Overview ─────────

const samples = new Map();
export const overview = {
  title: "Overview", every: 30_000, identity: "control",
  lede: "Health and capacity of the node you are connected to.",
  async load(session) {
    const target = session.control();
    const { status, body: health } = await readLed(target, "health");
    const key = `${target.instance}/${target.node}`;
    const history = samples.get(key) ?? samples.set(key, []).get(key);
    history.push([Date.now(), health]);
    if (history.length > 480) history.shift();
    const node = h("div", { class: "stack" });
    const found = concerns(health);
    node.append(...[this.sky(status, health), found.length > 0 && panel("Needs attention", h("ul", { class: "concerns" }, found.map(([state, words]) => h("li", { class: `is-${state}` }, d.icon(state === "bad" ? "bad" : "wait"), words)))), ...this.figures(health, history)].filter(Boolean));
    return [node];
  },
  sky(status, health) {
    const serving = status === 200 && health.lifecycle === "serving", ready = serving && health.ready;
    const covered = health.readiness_coverage ?? {};
    const word = ready ? "Serving" : serving ? "Serving, not ready" : `Not serving (${text(health.lifecycle) || `HTTP ${status}`})`;
    return h("section", { class: `sky sky--${ready ? "good" : serving ? "wait" : "bad"}` },
      h("div", { class: "sky__sun", "aria-hidden": "true" }, h("i"), h("i"), h("i")),
      h("div", { class: "sky__haze", "aria-hidden": "true" }, h("i"), h("i"), h("i"), h("i")),
      h("div", { class: "sky__text" }, h("p", { class: "sky__word" }, d.icon(ready ? "good" : serving ? "wait" : "bad"), word),
        h("p", {}, covered.expected_groups != null ? `${plain(covered.healthy_groups)} of ${plain(covered.expected_groups)} database groups were healthy at the last readiness check.` : "The first readiness check has not finished."),
        health.standalone_recovery_pending === true && h("p", {}, "A stopped-instance recovery is pending.")));
  },
  figures(health, history) {
    const memory = health.memory_admission ?? {}, disk = health.persistent_disk ?? {}, audit = health.service_audit ?? {};
    const groups = health.groups ?? [], sum = (pick) => groups.reduce((total, group) => total + (number(pick(group)) || 0), 0);
    const tiles = [
      ["Documents", sum((g) => g.capacity?.documents), count],
      ["Document data", sum((g) => g.capacity?.logical_bytes), bytes],
      ["Database groups", groups.length, count],
      ["Operations in flight", number(health.admission?.inflight_operations), count],
    ].map(([label, value, format]) => {
      const figure = h("b");
      figure.rolled = overview.last?.[label] ?? 0;
      (overview.last ??= {})[label] = value;
      roll(figure, value, format);
      return h("div", { class: "tile" }, h("span", {}, label), figure);
    });
    const series = (pick) => history.map(([at, sample]) => [at, number(pick(sample))]);
    const retention = audit.retention ?? {};
    return [
      h("div", { class: "tiles" }, tiles),
      h("div", { class: "pair" },
        panel(null, line("Memory in use", series((x) => x.memory_admission?.used_bytes), { format: bytes, ceiling: number(memory.high_water_bytes) })),
        panel(null, line("Disk charged", series((x) => x.persistent_disk?.charged_bytes), { format: bytes, ceiling: number(disk.max_bytes) }))),
      panel("Capacity", h("div", { class: "meters" },
        meter("Memory", number(memory.used_bytes), number(memory.high_water_bytes), bytes),
        meter("Disk budget", number(disk.charged_bytes), number(disk.max_bytes), bytes),
        meter("Service audit, live", number(retention.hot_bytes), number(retention.hot_budget_bytes), bytes),
        meter("Service audit, archived", number(retention.archive_bytes), number(retention.archive_budget_bytes), bytes))),
      panel("Database groups", table("Database groups", [["Tenant"], ["State"], ["Documents", "number"], ["Data", "number"], ["Of its limit", "number"], ["Live audit", "number"], ["Compaction"]],
        groups.map((g) => [code(g.tenant),
          g.store_available === false ? badge("bad", "Store closed") : g.quorum === true ? badge("good", "Healthy") : g.quorum === false ? badge("bad", "Quorum not confirmed") : badge("off", "Not checked"),
          count(number(g.capacity?.documents)), bytes(number(g.capacity?.logical_bytes)), this.share(number(g.capacity?.logical_bytes), number(g.capacity?.logical_budget_bytes)), bytes(number(g.retention?.hot_bytes)),
          plain((g.storage ?? health.storage)?.compaction_phase)]))),
      h("div", { class: "pair" },
        panel("Backup requests since start", table("Backup requests", [["Request"], ["Running", "number"], ["Done", "number"], ["Denied", "number"], ["Failed", "number"], ["Cancelled", "number"]],
          Object.entries(health.backup_requests ?? {}).map(([name, x]) => [name, ...[x.inflight, x.returned_ok, x.returned_denied, x.returned_error, x.cancelled].map((v) => count(number(v)))]))),
        panel("This connection", facts(
          health.credential_expires_at_ms && ["Your token expires", `${d.until(number(health.credential_expires_at_ms))} (${d.time(number(health.credential_expires_at_ms))})`],
          ["Admission", health.admission?.pressured ? badge("bad", "Refusing work: memory pressure") : health.admission?.sample_usable === false ? badge("wait", "Memory use is not measured") : badge("good", "Accepting work")],
          ["Page updates", "Each update adds one record to the service audit log. They stop while this page is out of sight."]))),
      h("details", { class: "panel", "data-keep": "report" }, h("summary", {}, "Full health report"), json(health)),
    ];
  },
  share(used, limit) {
    const { share, state } = level(used, limit);
    return h("span", { class: `share share--${state}`, title: `The limit is ${bytes(limit)}` }, percent(share));
  },
};

// ───────── Data ─────────

/**
 * The filter of a query: rows of conditions, or JSON for what rows cannot say.
 * `state` is {rows, json}; `json` is text while the operator writes it.
 */
function conditions(state, fields) {
  const node = h("div", { class: "conditions" }), known = h("datalist", { id: "query-fields" }, [...fields].map(([path, { type, indexed }]) => h("option", { value: path }, [type, indexed && "indexed"].filter(Boolean).join(", "))));
  let read;
  const asRows = () => {
    const list = h("div", { class: "stack stack--tight" }), problems = new Map();
    const line = (row) => {
      const about = h("small"), value = mono({ value: row.value, "aria-label": "Value", oninput: () => { row.value = value.value; clear(); } });
      const clear = () => { about.classList.remove("problem"); say(); };
      const say = () => {
        const name = row.field.trim(), found = fields.get(name);
        value.hidden = bare(row.op);
        value.placeholder = found?.type ? (many(row.op) ? `${found.type}, separated by commas` : found.type) : many(row.op) ? "values, separated by commas" : "value";
        about.textContent = name && !found?.indexed ? "This field has no index." : "";
      };
      const field = mono({ value: row.field, list: "query-fields", placeholder: "/field", "aria-label": "Field", oninput: () => { row.field = field.value; clear(); } });
      problems.set(row, (message) => { about.classList.add("problem"); about.textContent = message; (row.field.trim() ? value : field).focus(); });
      say();
      return h("div", { class: "condition" }, field, h("div", {}, d.select(OPERATORS, row.op, (op) => { row.op = op; clear(); })), value,
        h("button", { type: "button", class: "icon-button", "aria-label": "Remove this condition", title: "Remove", onclick: () => { state.rows.splice(state.rows.indexOf(row), 1); asRows(); } }, d.icon("close")), about);
    };
    if (!state.rows.length) state.rows.push({ field: "", op: "eq", value: "" });
    list.append(...state.rows.map(line));
    list.querySelectorAll("select").forEach((select) => select.setAttribute("aria-label", "Comparison"));
    node.replaceChildren(h("p", { class: "label" }, "Documents where all of these hold"), known, list, h("div", { class: "actions" },
      button("Add a condition", () => { state.rows.push({ field: "", op: "eq", value: "" }); asRows(); node.querySelector(".condition:last-child input").focus(); }, { mark: "add" }),
      button("Write as JSON", () => {
        // What is not finished yet has no JSON; the rest is worth keeping.
        let filter = {}; try { filter = fromRows(state.rows, fields); } catch { /* starts empty */ }
        state.json = print(filter); asJson();
      }, { kind: "quiet" })));
    read = () => {
      try { return fromRows(state.rows, fields); }
      catch (error) { problems.get(state.rows[error.row])(error.message); return undefined; }
    };
  };
  const asJson = () => {
    const filter = editor(state.json, { rows: 5, label: "Filter as JSON" }), problem = h("p", { class: "note" });
    filter.area.addEventListener("input", () => { state.json = filter.area.value; });
    node.replaceChildren(h("p", { class: "label" }, "Filter as JSON"), filter.node, h("small", {}, 'For example {"/status": "open", "or": [{"/amount": {"gte": 10}}, {"/vip": true}]}'), h("div", { class: "actions" },
      button("Use the form", () => {
        const value = filter.value(), rows = value && typeof value === "object" && toRows(value, fields);
        if (!rows) { problem.textContent = "The form cannot show this filter without changing it, so it stays as JSON."; return; }
        state.rows = rows; state.json = undefined; asRows();
      }, { kind: "quiet" }), problem));
    read = () => { const value = filter.value(); if (value === undefined) filter.area.focus(); return value; };
  };
  if (state.json === undefined) asRows(); else asJson();
  return { node, read: () => read() };
}

const searches = {};
export const data = {
  title: "Data", identity: "tenant",
  lede: "Search and read documents. The console does not write documents.",
  async load(session, wanted) {
    if (!session.tenant().data) throw Object.assign(new Error("this identity has no data endpoint. Open an installed client profile"), { code: "UNSUPPORTED" });
    const { collections } = await session.schema(), names = Object.keys(collections);
    if (!names.length) return [panel(null, h("p", { class: "empty" }, "There are no collections yet."), actions(h("a", { class: "button button--primary", href: "#/collections/new" }, "Create a collection")))];
    if (wanted && !names.includes(wanted)) throw Object.assign(new Error(`there is no collection named ${wanted}`), { code: "NOT_FOUND" });
    const own = searches[session.key()] ??= { open: names[0], of: {} }, page = h("div", { class: "stack" });
    // Each collection keeps its own search: another one's fields rarely fit it.
    const open = (name, focus) => {
      own.open = name;
      // The operator may have gone to another page while the schema was read.
      if (/^#\/data(\/|$)/.test(location.hash)) history.replaceState(null, "", `#/data/${encodeURIComponent(name)}`);
      page.replaceChildren(...this.search(session, names, collections[name].definition, own.of[name] ??= { rows: [], sort: "", limit: "50" }, open));
      if (focus) page.querySelector("select").focus();
    };
    open(wanted ?? (names.includes(own.open) ? own.open : names[0]));
    return [page];
  },
  search(session, names, definition, state, open) {
    const results = h("div", { class: "stack" }), summary = h("p", { class: "note", role: "status" }), fields = fieldsOf(definition);
    const filter = conditions(state, fields);
    const sort = mono({ value: state.sort, placeholder: "-/amount, /name", oninput: () => { state.sort = sort.value; } });
    const limit = h("input", { type: "number", min: "1", max: "1000", value: state.limit, oninput: () => { state.limit = limit.value; } });
    const scan = d.toggle("Allow fields without an index", state.scan ?? false, (on) => { state.scan = on; });
    const allow = () => { state.scan = scan.querySelector("input").checked = true; run(); };
    const fail = async (error) => {
      summary.textContent = "";
      const mine = latest, reason = await this.elsewhere(session, error);
      if (mine === latest) show(results, explain(session, error, { reason }), error.code === "INDEX_REQUIRED" && !state.scan && actions(button("Allow fields without an index and search again", allow), note("Kasumi then reads documents one by one, up to this tenant's candidate limit.")));
    };
    let latest = 0;
    const ask = async (request, control, order) => {
      const mine = ++latest;
      control.classList.add("is-busy");
      try { const first = await read(session.tenant(), "query", request); if (mine === latest) this.rows(session, results, summary, request, first, order); }
      catch (error) { if (mine === latest) await fail(error); }
      finally { control.classList.remove("is-busy"); }
    };
    const run = (event) => {
      event?.preventDefault();
      const where = filter.read();
      if (where === undefined) return;
      const request = { collection: definition.name, filter: where, limit: Number(limit.value) || 50 };
      const by = sort.value.split(",").map((part) => part.trim()).filter(Boolean);
      if (by.length) request.sort = by;
      if (state.scan) request.allow_scan = true;
      return ask(request, go, order);
    };
    /** What a column heading does: up, then down, then the order Kasumi gives. */
    const order = {
      now: (path) => sort.value.trim() === path ? "ascending" : sort.value.trim() === `-${path}` ? "descending" : "none",
      next: (path) => { state.sort = sort.value = { none: path, ascending: `-${path}`, descending: "" }[order.now(path)]; run(); },
    };
    const go = button("Search", null, { kind: "primary", type: "submit" });
    const form = h("form", { class: "query", onsubmit: run },
      h("div", { class: "query__row" }, field("Collection", d.select(names.map((n) => [n]), definition.name, (name) => open(name, true))), field("Sort", sort, "Or choose a column heading in the results."), field("Rows", limit)),
      filter.node, h("div", { class: "actions query__go" }, go, scan, h("span", { class: "spacer" }), h("a", { href: `#/collections/${encodeURIComponent(definition.name)}` }, "Schema and indexes")));
    // An aggregate or snapshot query has too many parts for a form.
    const full = editor({ collection: definition.name, group_by: [], aggregate: { documents: { count: "*" } }, allow_scan: true }, { rows: 8, label: "Query" });
    const advanced = h("details", { class: "panel" }, h("summary", {}, "Write the whole query as JSON, for example to count or group"), full.node,
      actions(button("Run", async ({ currentTarget }) => {
        const request = full.value();
        if (request === undefined) return;
        await ask(request, currentTarget);
        results.scrollIntoView({ block: "nearest", behavior: d.still() ? "auto" : "smooth" });
      }, { kind: "primary" })));
    run();
    return [panel(null, form), advanced, summary, results];
  },
  rows(session, results, summary, request, first, order) {
    if (first.aggregates.length) {
      const values = Object.keys(first.aggregates[0].values ?? {}), groups = Object.keys(first.aggregates[0].group ?? {});
      summary.textContent = `${count(first.aggregates.length)} ${first.aggregates.length === 1 ? "group" : "groups"} at revision ${plain(first.revision)}.`;
      return show(results, table("Groups", [...groups.map((g) => [g]), ...values.map((v) => [v, "number"])],
        first.aggregates.map((row) => [...groups.map((g) => text(row.group[g])), ...values.map((v) => text(row.values[v]))])));
    }
    const rows = [...first.rows]; let cursor = first.cursor;
    const draw = (more) => {
      const seen = new Map();
      rows.forEach((row) => row.body && typeof row.body === "object" && Object.keys(row.body).forEach((key) => seen.set(key, (seen.get(key) ?? 0) + 1)));
      const columns = [...seen].sort((a, b) => b[1] - a[1]).slice(0, 5).map(([key]) => key);
      const held = (key) => rows.map((row) => row.body?.[key]).filter((x) => x !== undefined);
      const numeric = (key) => held(key).every((x) => typeof x !== "string" && Number.isFinite(number(x))) ? "number" : undefined;
      // Kasumi does not sort by lists and objects.
      const sortable = (key) => held(key).every((x) => x === null || typeof x !== "object" || x.rawJSON !== undefined);
      const heading = (key) => [key, numeric(key), order && sortable(key) ? { sorted: order.now(pointer(key)), sort: () => order.next(pointer(key)) } : undefined];
      summary.textContent = `${count(rows.length)}${cursor ? "+" : ""} ${rows.length === 1 && !cursor ? "document" : "documents"} at revision ${plain(first.revision)}.${seen.size > columns.length ? ` ${columns.length} of ${seen.size} fields are shown; open a document for all of them.` : ""}`;
      const content = [table("Documents", [["ID"], ...columns.map(heading), ["Version", "number"]],
        rows.map((row) => [button(row.id, () => this.document(row), { kind: "link" }), ...columns.map((key) => h("span", { class: "clip" }, text(row.body?.[key]))), plain(row.version)]),
        { empty: "No document matches.", open: (index) => this.document(rows[index]), linked: true }),
        cursor && actions(button("Load more", async ({ currentTarget }) => {
          currentTarget.classList.add("is-busy");
          try { const page = await read(session.tenant(), "query", { ...request, cursor }); rows.push(...page.rows); cursor = page.cursor; draw(true); }
          catch (error) { const reason = await this.elsewhere(session, error); currentTarget.classList.remove("is-busy"); results.querySelector(".failure")?.remove(); results.append(explain(session, error, { reason })); }
        }))].filter(Boolean);
      if (more) results.replaceChildren(...content); else show(results, content);
    };
    draw();
  },
  /**
   * Why no other node can be offered for a search. A profile names several
   * administrative nodes but one data address, which the chosen node never changes.
   */
  async elsewhere(session, error) {
    const target = session.tenant();
    if (target.nodes.length < 2 || !["UNAVAILABLE", "UNREACHABLE"].includes(error.code)) return undefined;
    let leader = null;
    try { leader = (await read(target, "status")).leader; } catch { leader = await survivor(target.nodes, target.node, async (node) => (await read({ ...target, node }, "status")).leader); }
    return ["Documents are read from ", code(target.data_endpoint), ", the only data address in this profile. The node chosen at the top does not change it. ",
      leader === null ? "No leader of this tenant is known now. During an election this passes by itself." : `Node ${plain(leader)} leads this tenant now. To search, use a profile whose data address is on that node.`];
  },
  document(row) {
    return d.dialog(row.id, () => [facts(["ID", ident(row.id)], ["Version", plain(row.version)], row.score !== null && row.score !== undefined && ["Score", plain(row.score)]), json(row.body)], { wide: true });
  },
};

// ───────── Collections ─────────

const TEMPLATE = {
  name: "invoices", write_mode: "mutable", retention_class: "operational", strict_read_audit: false,
  schema: { type: "object", properties: { status: { type: "string" }, amount: { type: "number" } } },
  indexes: [{ name: "status", fields: [{ path: "/status", kind: "string" }] }],
};
export const collections = {
  title: "Collections", identity: "tenant",
  lede: "Each collection has a JSON Schema and the indexes that queries can use.",
  heading: (name) => name === "new" ? { title: "New collection", lede: "Write its JSON Schema and indexes. Kasumi checks them before it creates anything.", parent: true } : name ? { title: name, lede: "Its rules, indexes and schema.", parent: true } : {},
  async load(session, name) {
    if (name === "new") return this.create(session);
    const snapshot = await session.schema(true);
    if (name) return this.one(session, snapshot, name);
    const entries = Object.entries(snapshot.collections);
    return [actions(h("a", { class: "button button--primary", href: "#/collections/new" }, d.icon("add"), "New collection")),
      entries.length ? h("div", { class: "cards" }, entries.map(([key, { definition: c, archived_document_count: archived }]) =>
        h("a", { class: "card", href: `#/collections/${encodeURIComponent(key)}` }, h("h2", {}, key),
          h("p", {}, `${c.indexes.length} ${c.indexes.length === 1 ? "index" : "indexes"}, ${c.write_mode === "append_only" ? "append-only" : "mutable"}`),
          number(archived) > 0 && h("p", {}, `${count(number(archived))} archived documents`), d.icon("next"))))
        : h("p", { class: "empty" }, "There are no collections yet.")];
  },
  one(session, snapshot, name) {
    const found = snapshot.collections[name];
    if (!found) throw Object.assign(new Error(`there is no collection named ${name}`), { code: "NOT_FOUND" });
    const { definition } = found, key = `${session.key()}/collections/${name}`;
    const edit = async () => {
      const own = editor(draft(key) ?? definition, { rows: 22, label: "Definition" }), original = print(definition);
      const store = () => keep(key, own.area.value === original ? undefined : own.area.value);
      own.area.addEventListener("input", store);
      await d.dialog(`Edit ${name}`, (close) => [own.node, note("Kasumi checks every stored document against the new schema and rebuilds the indexes that changed. If you close this, your text stays until you close the tab."),
        h("div", { class: "actions" }, button("Start again", () => { own.area.value = original; own.value(); store(); }), h("span", { class: "spacer" }), button("Close", () => close()), button("Review", async () => {
          const next = own.value();
          if (next === undefined) return;
          if (canonical(next) === canonical(definition)) return d.toast("wait", "Nothing changed.");
          const request = { activation_id: `console:${crypto.randomUUID()}`, expected_incarnation: snapshot.incarnation, expected_schema_epoch: snapshot.schema_epoch, read_set: [],
            changes: [{ kind: "replace", definition: next, expected_data_epoch: found.data_epoch }] };
          const done = await change(session, { title: `Replace ${name}`, wide: true, body: changes(definition, next), label: "Replace collection", operation: "activate_schema", input: request,
            slow: "This is refused if the collection or its documents change after you opened it. Large collections can take minutes.", sent: () => remember(session, request) });
          if (done !== undefined) { keep(key, undefined); close(); session.reload(); }
        }, { kind: "primary" }))], { wide: true });
      go.replaceChildren(label());
    };
    const label = () => draft(key) === undefined ? "Edit" : "Continue editing", go = button(label(), edit);
    return [actions(h("a", { class: "button button--primary", href: `#/data/${encodeURIComponent(name)}` }, "Browse documents"), go, pending(session)),
      panel(null, facts(["Writes", definition.write_mode === "append_only" ? "Append-only" : "Insert, replace and delete"],
        ["Retention", definition.retention_class === "archivable_history" ? "Archivable history" : "Operational"],
        ["Reads", definition.strict_read_audit ? "Every read is audited" : "Not audited one by one"],
        ["Archived documents", count(number(found.archived_document_count))], ["Data epoch", plain(found.data_epoch)])),
      panel("Indexes", table("Indexes", [["Name"], ["Fields"], ["Kind"]], definition.indexes.map((index) => [index.name,
        index.fields.map((f, i) => [i ? ", " : "", code(f.path), ` ${f.kind.replaceAll("_", " ")}`]),
        [index.unique && "Unique", index.text && `Full text, ${index.text.analyzer.replace("_v1", "")}`].filter(Boolean).join(", ") || "Ordinary"]), { empty: "No indexes. Queries need “Allow fields without an index”." })),
      panel("Schema", json(definition.schema))];
  },
  create(session) {
    const key = `${session.key()}/collections/new`, own = editor(draft(key) ?? TEMPLATE, { rows: 22, label: "Definition" });
    own.area.addEventListener("input", () => keep(key, own.area.value === print(TEMPLATE) ? undefined : own.area.value));
    return [panel("Definition", own.node, note("Index kinds: string, number, boolean, decimal, string_array, number_array. Add ", code('"unique": true'), " for a unique index, or ", code('"text": {"analyzer": "japanese_v1"}'), " for full-text search."),
      actions(h("a", { class: "button", href: "#/collections", onclick: () => keep(key, undefined) }, "Cancel"), button("Create", async () => {
        const definition = own.value();
        if (definition === undefined) return;
        const done = await change(session, { title: `Create ${text(definition.name)}`, wide: true, body: json(definition), label: "Create collection", operation: "create_collection", input: definition });
        if (done !== undefined) { keep(key, undefined); location.hash = `#/collections/${encodeURIComponent(definition.name)}`; }
      }, { kind: "primary" })))];
  },
};
// The last schema change sent, so that an uncertain one can be looked up.
const lastChange = new Map();
const remember = (session, request) => lastChange.set(session.key(), request);
function pending(session) {
  const request = lastChange.get(session.key());
  return request && button("Check last schema change", async () => {
    try {
      const status = await read(session.tenant(), "schema_status", request);
      d.dialog("Last schema change", () => json(status));
    } catch (error) { d.dialog("Last schema change", () => explain(session, error)); }
  });
}

// ───────── Access ─────────

const ACTIONS = [["read", "Read"], ["write", "Write"], ["admin", "Administer"], ["audit", "Audit"]];
export const access = {
  title: "Access", identity: "tenant",
  lede: "Who can do what in this tenant. A principal without a grant can do nothing.",
  async load(session) {
    const [settings, { collections: known }] = await Promise.all([session.settings(), session.schema()]);
    const { value: next, stale, store } = edited(`${session.key()}/access`, settings.policy);
    const body = h("div"), title = h("h2"), me = session.tenant().principal, saved = new Set(settings.policy.grants.map(canonical));
    const names = h("datalist", { id: "collection-names" }, Object.keys(known).map((name) => h("option", { value: name })));
    const bar = saver(async () => {
      next.grants.forEach((grant) => { grant.principal = grant.principal.trim(); });
      const done = await change(session, { title: "Change access", wide: true, body: [this.gains(settings.policy, next), losesAdmin(me, settings.policy, next) && h("p", { class: "problem" }, "You will no longer administer this tenant with this identity, so you cannot undo this yourself."), exactly(settings.policy, next), note("This replaces the whole policy and takes effect at once.")],
        operation: "set_policy", input: { database: session.database(), expected: settings.policy, policy: next }, label: "Change access" });
      if (done !== undefined) { keep(`${session.key()}/access`, undefined); session.reload(); }
    }, () => { keep(`${session.key()}/access`, undefined); session.reload(); });
    const say = () => {
      store();
      const same = canonical(next) === canonical(settings.policy);
      title.textContent = `${count(next.grants.length)} ${next.grants.length === 1 ? "grant" : "grants"}`;
      // Splitting or reordering grants changes the policy, though nobody gains or loses by it.
      bar.say(same ? 0 : Math.max(1, policyChanges(settings.policy, next).length + (next.strict_read_audit !== settings.policy.strict_read_audit)), same ? undefined : policyProblem(next));
    };
    const row = (grant) => {
      const about = h("small");
      const mark = () => {
        about.textContent = grant.collection && !(grant.collection in known) ? "There is no such collection yet." : "";
        line.classList.toggle("is-changed", !saved.has(canonical(grant)));
        say();
      };
      const line = h("tr", {},
        h("td", {}, mono({ value: grant.principal, placeholder: "Who", "aria-label": "Principal", oninput: (e) => { grant.principal = e.target.value; mark(); } }), grant.principal === me && h("small", {}, "This is you")),
        h("td", {}, mono({ value: grant.collection ?? "", placeholder: "All collections", list: "collection-names", "aria-label": "Collection", oninput: (e) => { grant.collection = e.target.value || null; mark(); } }), about),
        ACTIONS.map(([action, label]) => h("td", { class: "tick", "data-label": label }, h("input", { type: "checkbox", checked: grant.actions.includes(action), "aria-label": `${label} for ${grant.principal || "new principal"}`, onchange: (e) => {
          grant.actions = ACTIONS.map(([a]) => a).filter((a) => a === action ? e.target.checked : grant.actions.includes(a)); mark();
        } }))),
        h("td", {}, h("button", { type: "button", class: "icon-button", title: "Remove", "aria-label": `Remove the grant for ${grant.principal || "new principal"}`, onclick: () => { next.grants.splice(next.grants.indexOf(grant), 1); draw(); } }, d.icon("close"))));
      mark();
      return line;
    };
    const search = h("input", { type: "search", placeholder: "Find a principal or collection", "aria-label": "Find a principal or collection", oninput: () => draw() });
    const draw = () => {
      const wanted = search.value.trim().toLowerCase();
      const found = next.grants.filter((grant) => !wanted || `${grant.principal}\n${grant.collection ?? "all collections"}`.toLowerCase().includes(wanted));
      body.replaceChildren(h("div", { class: "table" }, h("table", { class: "grants" },
        h("caption", { class: "unseen" }, "Grants"), h("thead", {}, h("tr", {}, ["Principal", "Collection", ...ACTIONS.map(([, label]) => label), ""].map((label, i) => h("th", { scope: "col", class: i > 1 && i < 6 ? "tick" : null }, label)))),
        h("tbody", {}, found.map(row))), !found.length && h("p", { class: "empty" }, wanted ? "No grant matches." : "Nobody has access.")));
      say();
    };
    draw();
    return [stale && outdated("the access policy", this.gains(stale.was, stale.value)), names,
      panel(null, h("div", { class: "panel__head" }, title, settings.policy.grants.length > 8 && search), body,
        actions(button("Add a grant", () => { search.value = ""; next.grants.push({ principal: "", collection: null, actions: ["read"] }); draw(); body.querySelector("tbody tr:last-child input").focus(); }, { mark: "add" }))),
      panel("Auditing", d.toggle("Audit every read in this tenant", next.strict_read_audit, (on) => { next.strict_read_audit = on; say(); })),
      note(`Policy epoch ${plain(settings.policy_epoch)}. Kasumi replaces the policy whole, so the console reads it again just before saving and stops if someone else changed it.`), bar.node];
  },
  gains(before, after) {
    const list = policyChanges(before, after), label = Object.fromEntries(ACTIONS);
    const words = (kind, mark, actions) => actions.map((action) => h("span", { class: `delta delta--${kind}` }, `${mark} ${label[action] ?? action}`));
    return h("div", { class: "stack stack--tight" },
      list.length > 0 && table("Who gains and loses", [["Principal"], ["Collection"], ["Gains"], ["Loses"]], list.map((x) => [code(x.principal), x.collection === null ? "All collections" : code(x.collection), words("gain", "+", x.gains), words("loss", "−", x.loses)])),
      before.strict_read_audit !== after.strict_read_audit && h("p", {}, after.strict_read_audit ? "Every read in this tenant will be audited." : "Reads in this tenant will no longer all be audited."),
      !list.length && before.strict_read_audit === after.strict_read_audit && h("p", {}, "Nobody gains or loses access. The grants are only written differently."));
  },
};

// ───────── Limits ─────────

const NAMES = { cursor_ttl_ms: "Cursor lifetime, in milliseconds", hot_bytes: "Live log", archive_bytes: "Archive",
  max_logical_bytes: "Document data", max_document_bytes: "One document", max_batch_bytes: "One batch", max_schema_bytes: "Schemas", max_result_bytes: "One result page", max_page_size: "Rows in a page", max_documents: "Number of documents", max_collections: "Number of collections",
  max_operations: "Operations in one transaction", max_read_assertions: "Read assertions in one transaction", max_transaction_bytes: "One transaction", max_active_transactions: "Open transactions", max_reserved_staging_bytes: "Reserved for open transactions", max_permanent_staged_bytes: "Kept transaction records",
  max_snapshot_leases: "Open snapshot leases", max_snapshot_lease_bytes: "Data held by snapshot leases", max_batch_operations: "Operations in one batch", max_feed_bytes: "Change feed", max_feed_events: "Events in the change feed", max_archive_segments: "Archived segments",
  max_cursors: "Open cursors", max_cursor_bytes: "Data held by cursors", max_snapshot_bytes: "One snapshot", max_mutation_receipt_bytes: "Mutation receipts", max_query_candidates: "Documents a query may read", max_query_groups: "Groups in one query" };
const words = (name) => { const label = name.replace(/^max_/, "").replace(/_bytes$/, "").replaceAll("_", " "); return NAMES[name] ?? label[0].toUpperCase() + label.slice(1); };
const PARTS = { history: "Change history", atomic: "Transactions and snapshots", audit_retention: "Audit log" };
// The tenant's own limits by what they are about. One that is not named here is shown with the rest.
const SECTIONS = [["Storage", ["max_documents", "max_logical_bytes", "max_collections", "max_document_bytes", "max_snapshot_bytes"]],
  ["Writes", ["max_batch_operations", "max_batch_bytes", "max_mutation_receipt_bytes"]],
  ["Queries", ["max_page_size", "max_result_bytes", "max_query_candidates", "max_query_groups", "max_cursors", "max_cursor_bytes", "cursor_ttl_ms"]],
  ["Schemas and access", ["max_schema_bytes", "max_schema_activation_bytes", "max_policy_grants"]]];
export const limits = {
  title: "Limits", identity: "tenant",
  lede: "The most this tenant may store, send in one request and keep open.",
  async load(session) {
    const settings = await session.settings(), key = `${session.key()}/limits`, { value: next, stale, store } = edited(key, settings.limits);
    const bar = saver(async () => {
      const done = await change(session, { title: "Change limits", wide: true, body: [this.list(limitChanges(settings.limits, next)), exactly(settings.limits, next)], label: "Change limits",
        operation: "set_limits", input: { database: session.database(), expected: settings.limits, limits: next } });
      if (done !== undefined) { keep(key, undefined); session.reload(); }
    }, () => { keep(key, undefined); session.reload(); });
    const inputs = [];
    const input = (owner, original, path) => {
      const name = path.at(-1), key = path.join("."), sized = name.endsWith("bytes"), format = (value) => sized ? sizeText(text(value)) : text(value);
      let readable = true;
      const node = mono({ value: format(owner[name]), inputmode: sized ? "text" : "numeric", required: true, disabled: FIXED.has(key), oninput: () => {
        const digits = sized ? parseSize(node.value) : /^\s*\d+\s*$/.test(node.value) ? String(BigInt(node.value.trim())) : undefined;
        readable = digits !== undefined;
        if (readable) owner[name] = parse(digits);
        total();
      } });
      const row = field(words(name), node, " "), hint = row.querySelector("small"), most = MOST[key];
      const say = ({ most: over, least, of } = {}) => {
        const bad = !readable || over !== undefined || least !== undefined, value = text(owner[name]), changed = value !== text(original[name]), size = number(owner[name]);
        if (bad) node.setAttribute("aria-invalid", "true"); else node.removeAttribute("aria-invalid");
        row.classList.toggle("is-changed", changed && !bad);
        hint.classList.toggle("problem", bad);
        const bound = (digits) => sized ? sizeText(digits) : count(Number(digits));
        hint.textContent = !readable ? (sized ? "Enter a size such as 64 MiB, or a whole number of bytes." : "Enter a whole number.")
          : over !== undefined ? `Kasumi allows at most ${bound(over)}.`
          : of ? `Must be at least ${bound(least)}, the limit “${words(of.split(".").at(-1))}”.`
          : least !== undefined ? `Must be at least ${bound(least)}.`
          : FIXED.has(key) ? `${count(size)} bytes. Only Control maintenance changes this.`
          : [sized ? `${count(size)} bytes` : name.endsWith("_ms") ? `${count(size / 1000)} seconds` : size >= 1e4 ? count(size) : "", changed ? `was ${format(original[name])}` : "",
            most !== undefined && (value === String(most) ? "the most allowed" : `at most ${bound(String(most))}`)].filter(Boolean).join(", ").replace(/^./, (first) => first.toUpperCase());
        return bad;
      };
      inputs.push({ key, name, say, readable: () => readable });
      return row;
    };
    const total = () => {
      store();
      const problems = limitProblems(next, settings.limits), bad = inputs.filter(({ key, say }) => say(problems.get(key))), changed = limitChanges(settings.limits, next).length;
      // Nothing is wrong with a page that nobody has touched.
      const touched = changed > 0 || inputs.some(({ readable }) => !readable());
      bar.say(changed, touched && bad.length ? bad.length === 1 ? `“${words(bad[0].name)}” is not valid yet` : `${bad.length} limits are not valid yet` : undefined);
    };
    const nested = (key) => next[key] !== null && typeof next[key] === "object" && !next[key].rawJSON;
    const group = (title, owner, original, keys, within = []) => keys.length > 0 && panel(title, h("div", { class: "fields" }, keys.map((key) => input(owner, original, [...within, key]))));
    const all = Object.keys(next), named = new Set(SECTIONS.flatMap(([, keys]) => keys));
    const content = [stale && outdated("the limits", this.list(limitChanges(stale.was, stale.value))),
      ...SECTIONS.map(([title, keys]) => group(title, next, settings.limits, keys.filter((key) => key in next))),
      ...all.filter(nested).map((key) => group(PARTS[key] ?? words(key), next[key], settings.limits[key], Object.keys(next[key]), [key])),
      group("Backups and tenant lifecycle", next, settings.limits, all.filter((key) => !named.has(key) && !nested(key))), bar.node];
    total();
    return content;
  },
  list(found) {
    const show = (path, value) => path.at(-1).endsWith("bytes") ? sizeText(text(value)) : text(value);
    return table("Limits that change", [["Limit"], ["Now", "number"], ["New", "number"]], found.map(([path, was, is]) => [[path.length > 1 && `${PARTS[path[0]] ?? words(path[0])}: `, words(path.at(-1))], show(path, was), h("b", {}, show(path, is))]));
  },
};

// ───────── Backups ─────────

const HISTORY = "kasumi-console-backups";
const recorded = () => { try { return JSON.parse(localStorage.getItem(HISTORY)) ?? []; } catch { return []; } };
const record = (entry) => localStorage.setItem(HISTORY, JSON.stringify([entry, ...recorded().filter((x) => x.session_id !== entry.session_id)].slice(0, 200)));
export const backups = {
  title: "Backups", identity: "tenant",
  lede: "A backup is a complete, encrypted copy of this tenant at one revision.",
  async load(session) {
    const incarnation = session.tenant().incarnation, list = h("div"), known = new Map();
    const destination = mono({ value: "local", required: true });
    const mine = () => recorded().filter((x) => x.incarnation === incarnation);
    const reference = (entry) => ({ destination: entry.destination, session_id: entry.session_id });
    const look = async (entry) => {
      known.set(entry.session_id, "reading"); draw();
      try { known.set(entry.session_id, await read(session.tenant(), "backup_status", reference(entry))); }
      catch (error) { known.set(entry.session_id, error); }
      draw();
    };
    const missing = (status) => status instanceof Error && status.code === "NOT_FOUND";
    const state = (status) => status === "reading" ? badge("wait", "Checking") : status === undefined ? badge("off", "Not checked")
      : missing(status) ? badge("off", "No record") : status instanceof Error ? badge("bad", status.code) : status.outcome === null ? badge("wait", "Not finished") : status.outcome.outcome === "complete" ? badge("good", "Complete") : badge("off", "Aborted");
    // The refusal does not reach this page as itself: Kasumi answers a failed
    // create or abort with UNKNOWN_OUTCOME. What can be read afterwards is who
    // leads, and whether Control has a record of the session.
    const leading = async () => {
      let found;
      try { found = backupLeaders(await read(session.tenant(), "status")); } catch { return []; }
      if (found.state === "ready") return [];
      const other = elsewhere(session.members(), found.leader, session.tenant().node);
      return [h("p", {}, found.text, " A backup is created or aborted on a node that leads both", found.state === "move" ? ". Switch to that node." : ", so Kasumi refuses it until one does."),
        other && button(`Switch to node ${other.node}`, () => session.useNode(other.node))].filter(Boolean);
    };
    const resolve = (entry) => async () => {
      await look(entry);
      const status = known.get(entry.session_id);
      return [h("p", {}, "This answer does not say whether the request was carried out. ",
          missing(status) ? "Kasumi has no record of this session now." : status instanceof Error ? ["The state of the session could not be read: ", code(status.code), "."] : ["The session is now: ", state(status)]),
        h("p", {}, "It is safe to send it again. Kasumi keeps one outcome for each session, and a repeat answers with it."), ...await leading()];
    };
    const create = (entry, options) => change(session, { operation: "backup_create", input: reference(entry), resolve: resolve(entry), slow: "This can take several minutes. Keep this page open.", ...options });
    const draw = () => list.replaceChildren(table("Backups", [["Started"], ["Session"], ["Destination"], ["State"], ["Revision", "number"], [""]], mine().map((entry) => {
      const status = known.get(entry.session_id), settled = status && status !== "reading" && !(status instanceof Error);
      const can = sessionActions(status);
      return [entry.at ? d.time(entry.at) : "Added by hand", ident(entry.session_id, "session ID"), entry.destination, state(status), settled ? plain(status.intent.revision) : "—",
        h("div", { class: "actions" }, button("Check", () => look(entry)),
          can.includes("verify") && button("Verify", async (event) => {
            event.target.classList.add("is-busy");
            try { const checkpoint = await read(session.tenant(), "backup_verify", { destination: entry.destination, backup_id: entry.session_id }); d.dialog("Backup verified", () => [note("Kasumi read the whole backup and its digests match."), json(checkpoint)]); }
            catch (error) { d.dialog("Backup not verified", () => explain(session, error)); }
            finally { event.target.classList.remove("is-busy"); }
          }),
          can.includes("finish") && button("Finish", async () => {
            const done = await create(entry, { title: "Finish backup", label: "Finish backup",
              body: note("Asks for the same session again. If its data was already written, Kasumi checks and completes it. If not, abort it and start a new backup.") });
            if (done !== undefined) look(entry);
          }),
          can.includes("again") && button("Send again", async () => {
            const done = await create(entry, { title: "Send backup again", label: "Send again",
              body: [note(missing(status) ? "Kasumi has no record of this session. This starts the backup under the same session ID." : "The state of this session could not be read. If Kasumi knows the session, this continues it; if not, this starts it."),
                facts(["Tenant", session.tenant().tenant], ["Destination", entry.destination], ["Session", code(entry.session_id)])] });
            if (done !== undefined) look(entry);
          }),
          can.includes("abort") && button("Abort", async () => {
            const reason = h("input", { type: "text", required: true, maxlength: "200" });
            const done = await change(session, { title: "Abort backup", danger: true, body: [note("The unfinished backup cannot be resumed or restored."), field("Reason", reason, "Kept with the session.")],
              operation: "backup_abort", input: () => ({ ...reference(entry), reason: reason.value }), label: "Abort backup", resolve: resolve(entry),
              // Whichever outcome is written first stays, and aborting then answers with it.
              summary: (after) => after.outcome?.outcome === "aborted" ? ["good", "The backup was aborted."] : ["bad", "The backup had already finished, so it was not aborted."] });
            if (done !== undefined) look(entry);
          }, { kind: "danger" }),
          can.includes("cleanup") && button("Delete its files", async () => {
            const done = await change(session, { title: "Delete aborted backup files", danger: true, confirm: entry.session_id.slice(0, 8), label: "Delete files",
              body: note("This permanently deletes up to 256 files that this aborted backup left at the destination. It cannot be undone."), operation: "backup_cleanup", input: { ...reference(entry), max_objects: 256 },
              summary: (after) => ["good", `${plain(after.deleted_objects)} ${number(after.deleted_objects) === 1 ? "file" : "files"} deleted${after.more_objects_observed ? "; there are more, so run it again" : ""}.`] });
            if (done !== undefined) look(entry);
          }, { kind: "danger" }))];
    }), { empty: "No backups started from this browser. Add one by its session ID." }));
    const start = async (event) => {
      event.preventDefault();
      // The ID is saved before it is sent: without it, a backup whose reply is
      // lost could not be found again.
      const entry = { session_id: crypto.randomUUID(), destination: destination.value.trim(), incarnation, at: Date.now() };
      await create(entry, { title: "Back up this tenant", label: "Start backup", sent: () => { record(entry); draw(); },
        body: facts(["Tenant", session.tenant().tenant], ["Destination", entry.destination], ["Session", code(entry.session_id)]) });
      if (mine().some((x) => x.session_id === entry.session_id)) look(entry);
    };
    const id = mono({ placeholder: "00000000-0000-4000-8000-000000000000", pattern: "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}", required: true });
    draw();
    mine().slice(0, 5).forEach(look);
    const leaders = h("div", { class: "actions" });
    leading().then((found) => leaders.replaceChildren(...found));
    return [panel("New backup", leaders, h("form", { class: "inline", onsubmit: start }, field("Destination", destination, "A destination configured on the server. A standalone installation has “local”."), button("Back up now", null, { kind: "primary", type: "submit" }))),
      panel("Backups", list, h("form", { class: "inline", onsubmit: (event) => {
        event.preventDefault();
        const entry = { session_id: id.value, destination: destination.value.trim(), incarnation };
        record(entry); id.value = ""; look(entry);
      } }, field("Add a backup by its session ID", id), button("Add", null, { type: "submit" }))),
      note("Kasumi has no list of backups, so this one is kept in this browser. Restore with ", code("kasumid"), " as the standalone guide describes; keep a copy of the installation's keys, because a backup cannot be read without them.")];
  },
};

// ───────── Audit ─────────

// The outcomes of work that went as it should. One this list does not know
// counts as trouble: a log must not hide what the page cannot read.
const FINE = new Set(["authorized_release", "committed", "started", "completed", "succeeded"]);
const troubled = (outcome) => !FINE.has(text(outcome));
const outcomeOf = (outcome) => troubled(outcome) ? badge("bad", text(outcome)) : text(outcome);
// An event kind with details arrives as {kind: details}; the record shows them.
const kindOf = (kind) => (typeof kind === "string" ? kind : Object.keys(kind)[0]).replaceAll("_", " ");
const auditStreams = {
  tenant: { label: "Tenant", identity: "tenant", capacity: "tenant_audit_capacity", pages: "tenant_audit_export", unwrap: (x) => x.capacity,
    keep: ["tenant", "incarnation", "stream_id", "next_sequence", "through_sequence", "snapshot_head", "snapshot_segments", "snapshot_tail_sha256", "previous_record_sha256", "ticket"],
    columns: [["Time"], ["Principal"], ["Action"], ["Collection"], ["Outcome"]],
    cells: ({ event: e }) => [d.time(number(e.timestamp_ms)), code(e.principal), text(e.action), plain(e.collection), outcomeOf(e.outcome)] },
  service: { label: "Service", identity: "control", capacity: "service_audit_capacity", pages: "service_audit_export", unwrap: (x) => x,
    keep: ["stream_id", "next_sequence", "through_sequence", "snapshot_segments", "snapshot_head", "snapshot_tail_sha256", "previous_record_sha256"],
    columns: [["Time"], ["Principal"], ["Event"], ["Tenant"], ["Outcome"]],
    cells: ({ timestamp_ms: at, event: e }) => [d.time(number(at)), code(plain(e.principal)), kindOf(e.kind), plain(e.tenant), outcomeOf(e.outcome)] },
};
export const audit = {
  title: "Audit", identity: "tenant",
  uses: (name) => (auditStreams[name] ?? auditStreams.tenant).identity,
  lede: "Every administrative action, and every read where strict auditing is on.",
  async load(session, name = "tenant") {
    const stream = auditStreams[name] ?? auditStreams.tenant, target = stream.identity === "control" ? session.control() : session.tenant();
    const tabs = h("nav", { class: "tabs", "aria-label": "Audit log" }, Object.entries(auditStreams).map(([key, { label }]) => h("a", { href: `#/audit/${key}`, "aria-current": auditStreams[key] === stream ? "page" : null }, label)));
    const capacity = stream.unwrap(await readLed(target, stream.capacity));
    const records = [], searchable = [], status = note(), out = h("div");
    let problems = false;
    const only = d.toggle("Only refused, failed or unknown", false, (on) => { problems = on; draw(); });
    const search = h("input", { type: "search", class: "search", placeholder: "Filter loaded records", "aria-label": "Filter loaded records", oninput: () => draw() });
    let cursor = null, page;
    const next = async () => {
      page = await readLed(target, stream.pages, { cursor, limit: 500 });
      records.push(...page.records);
      cursor = number(page.next_sequence) < number(page.through_sequence) ? Object.fromEntries(stream.keep.map((key) => [key, page[key]])) : null;
    };
    const draw = () => {
      const wanted = search.value.toLowerCase(), shown = [];
      // Records are append-only. Cache search text on demand and stop as soon
      // as we know there are more matches than will fit in the table.
      let truncated = false;
      for (let i = records.length - 1; i >= 0; i--) {
        if (problems && !troubled(records[i].event.outcome)) continue;
        if (wanted && !(searchable[i] ??= print(records[i], 0).toLowerCase()).includes(wanted)) continue;
        if (shown.length === 500) { truncated = true; break; }
        shown.push(records[i]);
      }
      status.textContent = cursor
        ? `These are the oldest ${count(records.length)} records, up to ${count(number(page.next_sequence))} of ${count(number(page.through_sequence))}. Load more to reach the newest.`
        : `All ${count(records.length)} records are loaded, newest first.`;
      if (truncated) status.textContent += " The table shows the last 500 of them that match.";
      out.replaceChildren(table("Audit records", [["#", "number"], ...stream.columns], shown.map((r) => [plain(r.sequence), ...stream.cells(r)]),
        { empty: records.length ? "No loaded record matches." : "The log is empty.", open: (i) => d.dialog(`Record ${plain(shown[i].sequence)}`, () => json(shown[i])) }));
    };
    const load = (label, pages) => button(label, async ({ currentTarget }) => {
      // Both buttons advance the same cursor. Report progress per page but
      // rebuild the table only when the batch finishes or a read fails.
      for (const control of more.children) control.disabled = true;
      currentTarget.classList.add("is-busy");
      let failure;
      try {
        for (let i = 0; i < pages && cursor; i++) {
          await next();
          if (!out.isConnected) return;
          status.textContent = `Loading… ${count(records.length)} records loaded.`;
        }
      } catch (error) { failure = error; }
      finally {
        for (const control of more.children) control.disabled = false;
        currentTarget.classList.remove("is-busy"); more.hidden = !cursor;
      }
      draw();
      if (failure) out.prepend(explain(session, failure));
    });
    const more = h("div", { class: "actions" }, load("Load more", 1), load("Load up to 10,000", 20));
    await next(); draw(); more.hidden = !cursor;
    return [tabs, panel("Space", h("div", { class: "meters" }, meter("Live log", number(capacity.hot_bytes), number(capacity.hot_budget_bytes), bytes), meter("Archive", number(capacity.archive_bytes), number(capacity.archive_budget_bytes), bytes)),
      note("The live log drains into the archive. When both are full, requests that need an audit record fail.")),
      panel("Records", h("div", { class: "actions" }, search, only, h("span", { class: "spacer" }),
        button("Save loaded records", () => {
          const url = URL.createObjectURL(new Blob(records.map((r) => `${print(r, 0)}\n`), { type: "application/x-ndjson" }));
          h("a", { href: url, download: `kasumi-${name}-audit.ndjson` }).click();
          setTimeout(() => URL.revokeObjectURL(url), 1000);
        })), h("div", { class: "actions" }, status, more), out, note("Kasumi serves the log oldest first. Reading it adds a record too."))];
  },
};

// ───────── Credentials ─────────

export const credentials = {
  title: "Credentials", identity: "control",
  lede: "Look up a credential family, and revoke one that should stop working.",
  async load(session) {
    const target = session.control(), out = h("div", { class: "stack" });
    // Kasumi keeps credential records only where it issues the tokens itself,
    // which its configuration allows in standalone mode alone.
    const { mode } = await read(target, "status").catch(() => ({}));
    if (mode === "replicated") return [panel(null, h("p", {}, "This is a replicated deployment. Its access tokens come from an external issuer, so Kasumi has no credentials to look up or revoke here. Use the issuer for that."))];
    const id = mono({ required: true, pattern: "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}", placeholder: "Credential family ID" });
    const look = async (family, control) => {
      let status;
      control?.classList.add("is-busy");
      try { status = await readLed(target, "credential_status", { family_id: family }); }
      catch (error) { show(out, explain(session, error, { again: () => look(family, control) })); return reveal(); }
      finally { control?.classList.remove("is-busy"); }
      const spec = status.specification, revoked = status.revoked_at_ms !== null, own = session.instance.identities.some((x) => x.family === family);
      show(out, panel(spec.principal, facts(["State", revoked ? badge("bad", `Revoked ${d.time(number(status.revoked_at_ms))}`) : badge("good", "Active")],
        ["Family", ident(family, "family ID")], ["Tenant", spec.tenant], ["Permissions", spec.scopes.join(", ")], ["For", spec.audience === "mcp" ? "MCP" : "The native API"],
        ["Each token lasts", `${count(number(spec.lifetime_seconds) / 60)} minutes`], ["Created", d.time(number(status.created_at_ms))],
        ["Bound to a client certificate", spec.client_certificate_sha256 ? "Yes" : "No"]),
        !revoked && actions(button("Revoke", async () => {
          const done = await change(session, { title: `Revoke ${spec.principal}`, danger: true, target, confirm: spec.principal, label: "Revoke credential", operation: "credential_revoke", input: { family_id: family },
            body: [note("Every token of this family stops working, and it cannot be renewed or restored. Whoever uses it needs a new credential."), own && h("p", { class: "failure" }, d.icon("bad"), "This is one of the identities this console is using. You will lose it.")] });
          if (done !== undefined) look(family);
        }, { kind: "danger" }))));
      reveal();
    };
    // The answer can appear below what fits on the screen.
    const reveal = () => out.scrollIntoView({ block: "nearest", behavior: d.still() ? "auto" : "smooth" });
    const families = session.instance.identities.filter((x) => x.family);
    return [families.length > 0 && panel("In this installation", table("Installed credentials", [["Profile"], ["Principal"], ["Tenant"], [""]], families.map((x) => [x.name, code(x.principal), x.tenant, button("Look up", ({ currentTarget }) => look(x.family, currentTarget), { "aria-label": `Look up ${x.principal}` })]))),
      panel("Another credential", h("form", { class: "inline", onsubmit: (event) => { event.preventDefault(); look(id.value, event.submitter); } }, field("Family ID", id), button("Look up", null, { type: "submit", kind: "primary" }))), out,
      note("Issue new credentials with ", code("kasumid credential create"), ". It writes the token to an owner-only file; the console never handles tokens.")];
  },
};

// ───────── Operations ─────────

// A command goes to its group's leader, so it is often written on one node and
// sent on another. What was written stays when the page reloads.
const written = { name: "add_learner", fields: {} };
export const operations = {
  title: "Operations", identity: "tenant",
  lede: "Maintenance and cluster work on this instance.",
  async load(session) {
    const target = session.tenant(), status = await read(target, "status");
    const task = (title, about, label, options) => h("div", { class: "task" }, h("div", {}, h("h3", {}, title), h("p", {}, about)),
      button(label, async () => { const done = await change(session, { title, ...options }); if (done !== undefined) session.reload(); }, { kind: options.danger ? "danger" : "plain" }));
    const other = elsewhere(session.members(), status.leader, status.node_id), alone = status.mode === "standalone";
    const suspended = status.suspended, leader = (id) => id === null ? badge("bad", "None: election or quorum recovery needed") : `Node ${plain(id)}`;
    const command = h("div");
    let draft;
    const pick = (name) => {
      written.name = name;
      const { fields, to } = COMMANDS[name];
      draft = editor(written.fields[name] ?? fields, { rows: 6, label: "Command fields" });
      draft.area.addEventListener("input", () => { written.fields[name] = draft.area.value; });
      command.replaceChildren(note("Send this command to ", to, "."), draft.node);
    };
    pick(written.name);
    const roles = session.instance.identities.filter((x) => !x.error); let as = roles.find((x) => x.name === written.as)?.name ?? target.identity;
    return [panel(`Tenant ${target.tenant ?? ""}`, facts(
        ["State", suspended ? badge("bad", "Suspended") : status.retired ? badge("off", "Retired") : badge("good", "Open")], ["Mode", text(status.mode)],
        ["Node", plain(status.node_id)], ["Leader", leader(status.leader)], ["Control leader", leader(status.control_leader)],
        ["Revision", count(number(status.revision))], ["Voters", (status.raft_voters ?? []).map(plain).join(", ") || "—"],
        ["Applied log index", plain(status.raft_applied_index)], ["Incarnation", ident(status.incarnation, "incarnation")]),
        other && h("div", { class: "failure failure--wait" }, d.icon("wait"), h("div", {}, h("p", {}, h("b", {}, `Node ${other.node} leads this tenant.`), " You are connected to another node, which cannot rotate or rewrap its keys."),
          button(`Switch to node ${other.node}`, () => session.useNode(other.node))))),
      panel("Maintenance",
        suspended ? task("Resume tenant", "Accept application reads and writes again.", "Resume", { operation: "set_suspended", input: { suspended: false }, label: "Resume tenant", body: note("Applications can use this tenant again at once.") })
          : task("Suspend tenant", "Refuse application requests until you resume. Data stays.", "Suspend", { danger: true, confirm: target.tenant ?? "suspend", operation: "set_suspended", input: { suspended: true }, label: "Suspend tenant", body: note("Every application request to this tenant fails until you resume it.") }),
        !session.identities("control").length ? h("div", { class: "task" }, h("div", {}, h("h3", {}, "Compact storage"), h("p", {}, "This needs a Control administrator. Open the installation's profiles directory, or its control.json.")), button("Compact", null, { disabled: true }))
          : task("Compact storage", "Start a compaction cycle on every database of this node. It runs in the background.", "Compact", { target: session.control(), operation: "compact", label: "Compact storage", body: note("The node stays available. Follow the phase on the overview."),
          summary: ({ body: { accepted, refused, databases } }) => number(refused) > 0
            ? ["bad", `Compaction was refused by ${databases.filter((x) => !x.accepted).map((x) => x.database).join(", ")}.`]
            : ["good", `Compaction requested on ${count(number(accepted))} ${number(accepted) === 1 ? "database" : "databases"}.`] }),
        task("Rotate the data key", "New writes use a new key. Data that is already stored stays readable.", "Rotate", { operation: "manage", input: { operation: "rotate_data_key" }, label: "Rotate key", body: note("This applies to the node you are connected to, which must be the tenant's leader.") }),
        task("Rewrap keys", "Encrypt this tenant's data keys again under the current wrapping key.", "Rewrap", { operation: "manage", input: { operation: "rewrap_keys" }, label: "Rewrap keys", body: note("Use this after you change the wrapping key. Keep the older wrapping-key versions for as long as you keep backups that need them. The node must be the tenant's leader.") })),
      // A standalone instance has no use for these, so they stay folded there.
      h(alone ? "details" : "section", { class: "panel" }, alone ? h("summary", {}, "Cluster commands, for replicated deployments") : h("h2", {}, "Cluster commands"),
        note("Follow the topology steps in the administration guide. A wrong voter set can cost the group its quorum. Kasumi refuses a wrong order or a wrong node, but often answers only ", code("UNKNOWN_OUTCOME"), ": compare the leader and the voters above before you send it again."),
        h("div", { class: "query__row" }, field("Command", d.select(Object.keys(COMMANDS).map((name) => [name, words(name)]), written.name, pick)), field("Identity", d.select(roles.map((x) => [x.name]), as, (name) => { as = written.as = name; }))), command,
        actions(button("Review", async () => {
          const fields = draft.value();
          if (fields === undefined) return;
          const chosen = written.name, input = { operation: chosen, ...fields };
          const done = await change(session, { title: words(chosen), danger: true, confirm: chosen, target: session.as(as), operation: "manage", input, leads: (status) => commandLeader(chosen, status), label: "Run command", body: json(input), slow: "This can take minutes while replicas catch up." });
          if (done !== undefined) { session.reload(); d.dialog(words(chosen), () => json(done)); }
        }, { kind: "primary" })))];
  },
};
