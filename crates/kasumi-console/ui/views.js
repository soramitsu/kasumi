// One function per page. Each gets the session and returns the page's content.

import { read, write } from "./api.js";
import { line, meter } from "./charts.js";
import * as d from "./dom.js";
import { h, button, badge, code, field, table, json, changes, bytes, count, plain, roll, show } from "./dom.js";
import { canonical, copy, number, parse, print, text } from "./json.js";
import { COMMANDS, backupLeaders, commandLeader, elsewhere, sessionActions } from "./leaders.js";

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

/** `known` replaces the general advice for an uncertain outcome and for where to go next. */
export function explain(session, error, known) {
  const leader = known ? undefined : elsewhere(session.members(), error.leader, error.node);
  const hint = {
    FORBIDDEN: "Choose another identity at the top of the page if you have one with this permission.",
    CONSOLE_TOKEN: "",
    CONTROL_QUORUM: leader ? "Only the node that leads Control can confirm a Control administrator. That another node refuses does not mean that it is in trouble."
      : "Control could not confirm this identity with most of its nodes. Check that enough of them are running. During an election this passes by itself.",
    UNREACHABLE: "Check that the instance is running and that this identity's certificate and token are current.",
  }[error.code];
  return h("div", { class: `failure${error.outcome === "unknown" ? " failure--unknown" : ""}`, role: "alert" }, d.icon("bad"),
    h("div", {}, h("p", {}, h("b", {}, code(error.code ?? "ERROR")), ` ${error.message}`),
      error.outcome === "unknown" && (known ?? h("p", {}, "This change may have been applied. Reload the page and check before you try again.")),
      error.outcome === "not_applied" && h("p", {}, "Nothing was changed."),
      hint && h("p", {}, hint),
      leader && button(`Switch to node ${leader.node}`, () => session.useNode(leader.node))));
}

/**
 * A node that does not lead the group in question often says no more than that
 * the outcome is uncertain. Ask it who does lead, so the page can offer that node.
 * The answer itself names the tenant's leader at most; `leads` picks another one.
 */
async function withLeader(target, error, leads) {
  if (!["CONTROL_QUORUM", "UNAVAILABLE", "UNKNOWN_OUTCOME"].includes(error.code) || (!leads && (error.leader ?? null) !== null)) return error;
  error.leader = null;
  try { const status = await read(target, "status"); error.leader = leads ? leads(status) : status.leader; } catch { /* no node to offer */ }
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
        problem.replaceChildren(explain(session, error, known));
        // A browser can still force a dialog shut; the outcome must be seen.
        if (!node.open) d.dialog(title, () => explain(session, error, known));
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
    node.append(this.sky(status, health), ...this.figures(health, history));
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
        meter("Service audit, archived", number(retention.archive_bytes), number(retention.archive_budget_bytes), bytes)),
        audit.persistence_failed === true && note("The service audit log cannot write. Requests that need an audit record fail until this is fixed.")),
      panel("Database groups", table("Database groups", [["Tenant"], ["State"], ["Documents", "number"], ["Data", "number"], ["Data limit", "number"], ["Live audit", "number"], ["Compaction"]],
        groups.map((g) => [code(g.tenant),
          g.store_available === false ? badge("bad", "Store closed") : g.quorum === true ? badge("good", "Healthy") : g.quorum === false ? badge("bad", "No quorum") : badge("off", "Not checked"),
          count(number(g.capacity?.documents)), bytes(number(g.capacity?.logical_bytes)), bytes(number(g.capacity?.logical_budget_bytes)), bytes(number(g.retention?.hot_bytes)),
          plain((g.storage ?? health.storage)?.compaction_phase)]))),
      h("div", { class: "pair" },
        panel("Backup requests since start", table("Backup requests", [["Request"], ["Running", "number"], ["Done", "number"], ["Denied", "number"], ["Failed", "number"], ["Cancelled", "number"]],
          Object.entries(health.backup_requests ?? {}).map(([name, x]) => [name, ...[x.inflight, x.returned_ok, x.returned_denied, x.returned_error, x.cancelled].map((v) => count(number(v)))]))),
        panel("This connection", facts(
          health.credential_expires_at_ms && ["Your token expires", `${d.until(number(health.credential_expires_at_ms))} (${d.time(number(health.credential_expires_at_ms))})`],
          ["Admission", health.admission?.pressured ? badge("bad", "Refusing work: memory pressure") : health.admission?.sample_usable === false ? badge("wait", "Memory use is not measured") : badge("good", "Accepting work")],
          ["Page updates", "Every 30 seconds while this page is open. Each update adds one record to the service audit log."]))),
      h("details", { class: "panel" }, h("summary", {}, "Full health report"), json(health)),
    ];
  },
};

// ───────── Data ─────────

const drafts = {};
export const data = {
  title: "Data", identity: "tenant",
  lede: "Search and read documents. The console does not write documents.",
  async load(session) {
    if (!session.tenant().data) throw Object.assign(new Error("this identity has no data endpoint. Open an installed client profile"), { code: "UNSUPPORTED" });
    const { collections } = await session.schema();
    const names = Object.keys(collections);
    if (!names.length) return [panel(null, h("p", { class: "empty" }, "There are no collections yet."), actions(h("a", { class: "button button--primary", href: "#/collections/new" }, "Create a collection")))];
    const draft = drafts[session.key()] ??= { collection: names[0], filter: "{}", sort: "", limit: "50" };
    if (!names.includes(draft.collection)) draft.collection = names[0];
    const results = h("div", { class: "stack" }), summary = h("p", { class: "note" });
    const filter = editor(draft.filter, { rows: 4, label: "Filter" });
    const sort = mono({ value: draft.sort, placeholder: "-/amount, /name" }), limit = h("input", { type: "number", min: "1", max: "1000", value: draft.limit });
    const scan = d.toggle("Allow fields without an index", draft.scan ?? false, (on) => { draft.scan = on; });
    const fields = h("p", { class: "chips" });
    const describe = () => fields.replaceChildren("Indexed: ", ...collections[draft.collection].definition.indexes.flatMap((index) => index.fields.map((f) => h("code", { title: `${index.name}, ${f.kind}` }, f.path))));
    const run = async (event) => {
      event?.preventDefault();
      const where = filter.value();
      if (where === undefined) return filter.area.focus();
      Object.assign(draft, { filter: filter.area.value, sort: sort.value, limit: limit.value });
      const request = { collection: draft.collection, filter: where, limit: Number(limit.value) || 50 };
      const order = sort.value.split(",").map((part) => part.trim()).filter(Boolean);
      if (order.length) request.sort = order;
      if (draft.scan) request.allow_scan = true;
      go.classList.add("is-busy");
      try { this.rows(session, results, summary, request, await read(session.tenant(), "query", request)); }
      catch (error) { summary.textContent = ""; show(results, explain(session, error)); }
      finally { go.classList.remove("is-busy"); }
    };
    const go = button("Search", null, { kind: "primary", type: "submit" });
    const form = h("form", { class: "query", onsubmit: run },
      h("div", { class: "query__row" },
        field("Collection", d.select(names.map((n) => [n]), draft.collection, (name) => { draft.collection = name; describe(); run(); })),
        field("Sort", sort), field("Rows", limit)),
      field("Filter", filter.area, 'For example {"/status": "open", "/amount": {"gte": 10}}'), filter.node.querySelector(".problem") ?? null,
      fields, h("div", { class: "actions" }, go, scan));
    describe();
    // An aggregate or snapshot query has too many parts for a form.
    const full = editor({ collection: draft.collection, group_by: [], aggregate: { documents: { count: "*" } }, allow_scan: true }, { rows: 8, label: "Query" });
    const advanced = h("details", { class: "panel" }, h("summary", {}, "Write the whole query as JSON"), full.node,
      actions(button("Run", async () => {
        const request = full.value();
        if (request === undefined) return;
        try { this.rows(session, results, summary, request, await read(session.tenant(), "query", request)); results.scrollIntoView({ block: "nearest", behavior: d.still() ? "auto" : "smooth" }); }
        catch (error) { summary.textContent = ""; show(results, explain(session, error)); }
      }, { kind: "primary" })));
    run();
    return [panel(null, form), advanced, summary, results];
  },
  rows(session, results, summary, request, first) {
    if (first.aggregates.length) {
      const values = Object.keys(first.aggregates[0].values ?? {}), groups = Object.keys(first.aggregates[0].group ?? {});
      summary.textContent = `${count(first.aggregates.length)} groups at revision ${plain(first.revision)}.`;
      return show(results, table("Groups", [...groups.map((g) => [g]), ...values.map((v) => [v, "number"])],
        first.aggregates.map((row) => [...groups.map((g) => text(row.group[g])), ...values.map((v) => text(row.values[v]))])));
    }
    const rows = [...first.rows]; let cursor = first.cursor;
    const draw = () => {
      const seen = new Map();
      rows.forEach((row) => row.body && typeof row.body === "object" && Object.keys(row.body).forEach((key) => seen.set(key, (seen.get(key) ?? 0) + 1)));
      const columns = [...seen].sort((a, b) => b[1] - a[1]).slice(0, 5).map(([key]) => key);
      const numeric = (key) => rows.every((row) => row.body?.[key] === undefined || Number.isFinite(number(row.body[key])) && typeof row.body[key] !== "string") ? "number" : undefined;
      summary.textContent = `${count(rows.length)}${cursor ? "+" : ""} documents at revision ${plain(first.revision)}.`;
      show(results, table("Documents", [["ID"], ...columns.map((key) => [key, numeric(key)]), ["Version", "number"]],
        rows.map((row) => [button(row.id, () => this.document(row), { kind: "link" }), ...columns.map((key) => h("span", { class: "clip" }, text(row.body?.[key]))), plain(row.version)]),
        { empty: "No document matches.", open: (index) => this.document(rows[index]) }),
        cursor && actions(button("Load more", async (event) => {
          event.target.classList.add("is-busy");
          try { const page = await read(session.tenant(), "query", { ...request, cursor }); rows.push(...page.rows); cursor = page.cursor; draw(); }
          catch (error) { results.append(explain(session, error)); event.target.classList.remove("is-busy"); }
        })));
    };
    draw();
  },
  document(row) {
    return d.dialog(row.id, () => [facts(["Version", plain(row.version)], row.score !== null && row.score !== undefined && ["Score", plain(row.score)]), json(row.body)], { wide: true });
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
    const { definition } = found;
    const edit = async () => {
      const draft = editor(definition, { rows: 22, label: "Definition" });
      await d.dialog(`Edit ${name}`, (close) => [draft.node, note("Kasumi checks every stored document against the new schema and rebuilds the indexes that changed."),
        h("div", { class: "actions actions--end" }, button("Cancel", () => close()), button("Review", async () => {
          const next = draft.value();
          if (next === undefined) return;
          if (canonical(next) === canonical(definition)) return d.toast("wait", "Nothing changed.");
          const request = { activation_id: `console:${crypto.randomUUID()}`, expected_incarnation: snapshot.incarnation, expected_schema_epoch: snapshot.schema_epoch, read_set: [],
            changes: [{ kind: "replace", definition: next, expected_data_epoch: found.data_epoch }] };
          const done = await change(session, { title: `Replace ${name}`, wide: true, body: changes(definition, next), label: "Replace collection", operation: "activate_schema", input: request,
            slow: "This is refused if the collection or its documents change after you opened it. Large collections can take minutes.", sent: () => remember(session, request) });
          if (done !== undefined) { close(); session.reload(); }
        }, { kind: "primary" }))], { wide: true });
    };
    return [actions(h("a", { class: "button", href: "#/collections" }, "All collections"), button("Edit", edit, { kind: "primary" }), pending(session)),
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
    const draft = editor(TEMPLATE, { rows: 22, label: "Definition" });
    return [panel("New collection", draft.node, note("Index kinds: string, number, boolean, decimal, string_array, number_array. Add ", code('"unique": true'), " for a unique index, or ", code('"text": {"analyzer": "japanese_v1"}'), " for full-text search."),
      actions(h("a", { class: "button", href: "#/collections" }, "Cancel"), button("Create", async () => {
        const definition = draft.value();
        if (definition === undefined) return;
        const done = await change(session, { title: `Create ${text(definition.name)}`, wide: true, body: json(definition), label: "Create collection", operation: "create_collection", input: definition });
        if (done !== undefined) location.hash = `#/collections/${encodeURIComponent(definition.name)}`;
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
    const draft = copy(settings.policy), body = h("div"), me = session.tenant().principal;
    const names = h("datalist", { id: "collection-names" }, Object.keys(known).map((name) => h("option", { value: name })));
    const save = button("Review changes", async () => {
      draft.grants.forEach((grant) => { grant.principal = grant.principal.trim(); });
      const done = await change(session, { title: "Change access", wide: true, body: [changes(settings.policy, draft), note("This replaces the whole policy and takes effect at once.")],
        operation: "set_policy", input: { database: session.database(), expected: settings.policy, policy: draft }, label: "Change access" });
      if (done !== undefined) session.reload();
    }, { kind: "primary" });
    const dirty = () => { save.disabled = canonical(draft) === canonical(settings.policy); };
    const row = (grant) => h("tr", {},
      h("td", {}, mono({ value: grant.principal, "aria-label": "Principal", oninput: (e) => { grant.principal = e.target.value; dirty(); } }), grant.principal === me && h("small", {}, "you")),
      h("td", {}, mono({ value: grant.collection ?? "", placeholder: "All collections", list: "collection-names", "aria-label": "Collection", oninput: (e) => { grant.collection = e.target.value || null; dirty(); } })),
      ACTIONS.map(([action, label]) => h("td", { class: "tick" }, h("input", { type: "checkbox", checked: grant.actions.includes(action), "aria-label": `${label} for ${grant.principal || "new principal"}`, onchange: (e) => {
        grant.actions = ACTIONS.map(([a]) => a).filter((a) => a === action ? e.target.checked : grant.actions.includes(a)); dirty();
      } }))),
      h("td", {}, h("button", { type: "button", class: "icon-button", "aria-label": `Remove the grant for ${grant.principal || "new principal"}`, onclick: () => { draft.grants.splice(draft.grants.indexOf(grant), 1); draw(); } }, d.icon("close"))));
    const draw = () => {
      body.replaceChildren(h("div", { class: "table" }, h("table", { class: "grants" },
        h("caption", { class: "unseen" }, "Grants"), h("thead", {}, h("tr", {}, ["Principal", "Collection", ...ACTIONS.map(([, label]) => label), ""].map((label, i) => h("th", { scope: "col", class: i > 1 && i < 6 ? "tick" : null }, label)))),
        h("tbody", {}, draft.grants.map(row)))));
      dirty();
    };
    draw();
    return [names, panel(`${draft.grants.length} grants`, body,
      actions(button("Add a grant", () => { draft.grants.push({ principal: "", collection: null, actions: ["read"] }); draw(); body.querySelector("tbody tr:last-child input").focus(); }, { mark: "add" }), save)),
      panel("Auditing", d.toggle("Audit every read in this tenant", draft.strict_read_audit, (on) => { draft.strict_read_audit = on; dirty(); })),
      note(`Policy epoch ${plain(settings.policy_epoch)}. Kasumi replaces the policy whole, so the console reads it again just before saving and stops if someone else changed it.`)];
  },
};

// ───────── Limits ─────────

const NAMES = { cursor_ttl_ms: "Cursor lifetime, in milliseconds", hot_bytes: "Live log bytes", max_logical_bytes: "Document data bytes" };
const words = (name) => { const label = name.replace(/^max_/, "").replaceAll("_", " "); return NAMES[name] ?? label[0].toUpperCase() + label.slice(1); };
export const limits = {
  title: "Limits", identity: "tenant",
  lede: "The most this tenant may store, send in one request and keep open.",
  async load(session) {
    const settings = await session.settings(), draft = copy(settings.limits);
    const save = button("Review changes", async () => {
      const done = await change(session, { title: "Change limits", wide: true, body: changes(settings.limits, draft), label: "Change limits",
        operation: "set_limits", input: { database: session.database(), expected: settings.limits, limits: draft } });
      if (done !== undefined) session.reload();
    }, { kind: "primary", disabled: true });
    const input = (owner, original, name) => {
      const hint = h("small"), isBytes = name.endsWith("bytes");
      const node = mono({ value: text(owner[name]), inputmode: "numeric", pattern: "[0-9]+", required: true, oninput: () => {
        const good = /^(0|[1-9][0-9]*)$/.test(node.value);
        node.toggleAttribute("aria-invalid", !good);
        if (good) owner[name] = parse(node.value);
        say(); save.disabled = !good || canonical(draft) === canonical(settings.limits);
      } });
      const say = () => {
        const changed = text(owner[name]) !== text(original[name]);
        row.classList.toggle("is-changed", changed);
        hint.textContent = [isBytes ? bytes(number(owner[name])) : name.endsWith("_ms") ? `${count(number(owner[name]) / 1000)} seconds` : "", changed ? `was ${text(original[name])}` : ""].filter(Boolean).join(", ");
      };
      const row = field(words(name), node); row.append(hint); say();
      return row;
    };
    const group = (title, owner, original) => panel(title, h("div", { class: "fields" }, Object.keys(owner).filter((key) => typeof owner[key] !== "object" || owner[key]?.rawJSON).map((key) => input(owner, original, key))));
    return [h("div", { class: "actions actions--float" }, save), group("Tenant", draft, settings.limits),
      ...Object.keys(draft).filter((key) => typeof draft[key] === "object" && !draft[key].rawJSON).map((key) =>
        group({ history: "Change history", atomic: "Transactions and snapshots", audit_retention: "Audit log" }[key] ?? words(key), draft[key], settings.limits[key]))];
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
      return [entry.at ? d.time(entry.at) : "Added by hand", code(entry.session_id), entry.destination, state(status), settled ? plain(status.intent.revision) : "—",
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

// An event kind with details arrives as {kind: details}; the record shows them.
const kindOf = (kind) => (typeof kind === "string" ? kind : Object.keys(kind)[0]).replaceAll("_", " ");
const auditStreams = {
  tenant: { label: "Tenant", identity: "tenant", capacity: "tenant_audit_capacity", pages: "tenant_audit_export", unwrap: (x) => x.capacity,
    keep: ["tenant", "incarnation", "stream_id", "next_sequence", "through_sequence", "snapshot_head", "snapshot_segments", "snapshot_tail_sha256", "previous_record_sha256", "ticket"],
    columns: [["Time"], ["Principal"], ["Action"], ["Collection"], ["Outcome"]],
    cells: ({ event: e }) => [d.time(number(e.timestamp_ms)), code(e.principal), text(e.action), plain(e.collection), text(e.outcome)] },
  service: { label: "Service", identity: "control", capacity: "service_audit_capacity", pages: "service_audit_export", unwrap: (x) => x,
    keep: ["stream_id", "next_sequence", "through_sequence", "snapshot_segments", "snapshot_head", "snapshot_tail_sha256", "previous_record_sha256"],
    columns: [["Time"], ["Principal"], ["Event"], ["Tenant"], ["Outcome"]],
    cells: ({ timestamp_ms: at, event: e }) => [d.time(number(at)), code(plain(e.principal)), kindOf(e.kind), plain(e.tenant), text(e.outcome)] },
};
export const audit = {
  title: "Audit", identity: "tenant",
  lede: "Every administrative action, and every read where strict auditing is on.",
  async load(session, name = "tenant") {
    const stream = auditStreams[name] ?? auditStreams.tenant, target = stream.identity === "control" ? session.control() : session.tenant();
    const tabs = h("nav", { class: "tabs", "aria-label": "Audit log" }, Object.entries(auditStreams).map(([key, { label }]) => h("a", { href: `#/audit/${key}`, "aria-current": auditStreams[key] === stream ? "page" : null }, label)));
    const capacity = stream.unwrap(await readLed(target, stream.capacity));
    const records = [], searchable = [], status = note(), out = h("div");
    const search = h("input", { type: "search", placeholder: "Filter loaded records", "aria-label": "Filter loaded records", oninput: () => draw() });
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
        if (wanted && !(searchable[i] ??= print(records[i], 0).toLowerCase()).includes(wanted)) continue;
        if (shown.length === 500) { truncated = true; break; }
        shown.push(records[i]);
      }
      status.textContent = `${count(records.length)} records loaded${cursor ? `, up to ${count(number(page.next_sequence))} of ${count(number(page.through_sequence))}` : ", the whole log"}. ${truncated ? "The newest 500 are shown." : "Newest first."}`;
      out.replaceChildren(table("Audit records", [["#", "number"], ...stream.columns], shown.map((r) => [plain(r.sequence), ...stream.cells(r)]), { open: (i) => d.dialog(`Record ${plain(shown[i].sequence)}`, () => json(shown[i])) }));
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
      panel("Records", h("div", { class: "actions" }, search,
        button("Save loaded records", () => {
          const url = URL.createObjectURL(new Blob(records.map((r) => `${print(r, 0)}\n`), { type: "application/x-ndjson" }));
          h("a", { href: url, download: `kasumi-${name}-audit.ndjson` }).click();
          setTimeout(() => URL.revokeObjectURL(url), 1000);
        })), status, out, more, note("Kasumi serves the log oldest first, so the newest records arrive last. Reading it adds a record too."))];
  },
};

// ───────── Credentials ─────────

export const credentials = {
  title: "Credentials", identity: "control",
  lede: "Look up a credential family, and revoke one that should stop working.",
  async load(session) {
    const target = session.control(), out = h("div", { class: "stack" });
    const id = mono({ required: true, pattern: "[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}", placeholder: "Credential family ID" });
    const look = async (family) => {
      let status;
      try { status = await readLed(target, "credential_status", { family_id: family }); }
      catch (error) { return show(out, explain(session, error)); }
      const spec = status.specification, revoked = status.revoked_at_ms !== null, own = session.instance.identities.some((x) => x.family === family);
      show(out, panel(spec.principal, facts(["State", revoked ? badge("bad", `Revoked ${d.time(number(status.revoked_at_ms))}`) : badge("good", "Active")],
        ["Family", code(family)], ["Tenant", spec.tenant], ["Permissions", spec.scopes.join(", ")], ["For", spec.audience === "mcp" ? "MCP" : "The native API"],
        ["Each token lasts", `${count(number(spec.lifetime_seconds) / 60)} minutes`], ["Created", d.time(number(status.created_at_ms))],
        ["Bound to a client certificate", spec.client_certificate_sha256 ? "Yes" : "No"]),
        !revoked && actions(button("Revoke", async () => {
          const done = await change(session, { title: `Revoke ${spec.principal}`, danger: true, target, confirm: spec.principal, label: "Revoke credential", operation: "credential_revoke", input: { family_id: family },
            body: [note("Every token of this family stops working, and it cannot be renewed or restored. Whoever uses it needs a new credential."), own && h("p", { class: "failure" }, d.icon("bad"), "This is one of the identities this console is using. You will lose it.")] });
          if (done !== undefined) look(family);
        }, { kind: "danger" }))));
    };
    const families = session.instance.identities.filter((x) => x.family);
    return [families.length > 0 && panel("In this installation", table("Installed credentials", [["Profile"], ["Principal"], ["Tenant"], [""]], families.map((x) => [x.name, code(x.principal), x.tenant, button("Look up", () => look(x.family))]))),
      panel("Another credential", h("form", { class: "inline", onsubmit: (event) => { event.preventDefault(); look(id.value); } }, field("Family ID", id), button("Look up", null, { type: "submit", kind: "primary" }))), out,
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
        ["Applied log index", plain(status.raft_applied_index)], ["Incarnation", code(status.incarnation)])),
      panel("Maintenance",
        suspended ? task("Resume tenant", "Accept application reads and writes again.", "Resume", { operation: "set_suspended", input: { suspended: false }, label: "Resume tenant", body: note("Applications can use this tenant again at once.") })
          : task("Suspend tenant", "Refuse application requests until you resume. Data stays.", "Suspend", { danger: true, confirm: target.tenant ?? "suspend", operation: "set_suspended", input: { suspended: true }, label: "Suspend tenant", body: note("Every application request to this tenant fails until you resume it.") }),
        task("Compact storage", "Start a compaction cycle on every database of this node. It runs in the background.", "Compact", { target: session.control(), operation: "compact", label: "Compact storage", body: note("The node stays available. Follow the phase on the overview."),
          summary: ({ body: { accepted, refused, databases } }) => number(refused) > 0
            ? ["bad", `Compaction was refused by ${databases.filter((x) => !x.accepted).map((x) => x.database).join(", ")}.`]
            : ["good", `Compaction requested on ${count(number(accepted))} ${number(accepted) === 1 ? "database" : "databases"}.`] }),
        task("Rotate the data key", "New writes use a new key. Data that is already stored stays readable.", "Rotate", { operation: "manage", input: { operation: "rotate_data_key" }, label: "Rotate key", body: note("This applies to the node you are connected to, which must be the tenant's leader.") }),
        task("Rewrap keys", "Encrypt this tenant's data keys again under the current wrapping key.", "Rewrap", { operation: "manage", input: { operation: "rewrap_keys" }, label: "Rewrap keys", body: note("Use this after you change the wrapping key. Keep the older wrapping-key versions for as long as you keep backups that need them. The node must be the tenant's leader.") })),
      panel("Cluster commands", note("For replicated deployments. Follow the topology steps in the administration guide. A wrong voter set can cost the group its quorum. Kasumi refuses a wrong order or a wrong node, but often answers only ", code("UNKNOWN_OUTCOME"), ": compare the leader and the voters above before you send it again."),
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
