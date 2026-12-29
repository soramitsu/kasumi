// What the pages say in words: what needs attention, and what a change does.

import { isRaw, number, text } from "./json.js";

/** The levels at which a meter, and the list of concerns, say so. */
export const level = (used, limit) => {
  const share = limit > 0 && Number.isFinite(used) ? Math.min(1, Math.max(0, used / limit)) : NaN;
  return { share, state: share >= 0.95 ? "critical" : share >= 0.8 ? "warning" : "normal" };
};
export const percent = (share) => Number.isFinite(share) ? `${(share * 100).toLocaleString("en", { maximumFractionDigits: share < 0.1 ? 1 : 0 })}%` : "unknown";

/** What a health report shows that somebody should look at, worst first: [state, text]. */
export function concerns(health) {
  const { memory_admission: memory = {}, persistent_disk: disk = {}, service_audit: audit = {}, admission = {} } = health, retention = audit.retention ?? {};
  const found = [];
  const full = (used, limit, say) => {
    const { share, state } = level(number(used), number(limit));
    if (state !== "normal") found.push([state === "critical" ? "bad" : "wait", say(percent(share))]);
  };
  if (audit.persistence_failed === true) found.push(["bad", "The service audit log cannot write. Requests that need an audit record fail until this is fixed."]);
  if (admission.pressured === true) found.push(["bad", "This node is refusing work because memory is short."]);
  for (const group of health.groups ?? []) {
    if (group.store_available === false) found.push(["bad", `The store of ${group.tenant} is closed.`]);
    // The newest probe had a second to answer, so a busy node can miss one too.
    else if (group.quorum === false) found.push(["bad", `${group.tenant} did not confirm a quorum at its last check. If this stays, check that enough of its nodes are running and not overloaded.`]);
    full(group.capacity?.logical_bytes, group.capacity?.logical_budget_bytes, (share) => `${group.tenant} has used ${share} of its data limit.`);
  }
  full(memory.used_bytes, memory.high_water_bytes, (share) => `Memory is ${share} full.`);
  full(disk.charged_bytes, disk.max_bytes, (share) => `The disk budget is ${share} used.`);
  full(retention.hot_bytes, retention.hot_budget_bytes, (share) => `The live service audit log is ${share} full.`);
  full(retention.archive_bytes, retention.archive_budget_bytes, (share) => `The service audit archive is ${share} full.`);
  return found.sort(([a], [b]) => (a === "bad" ? 0 : 1) - (b === "bad" ? 0 : 1));
}

/** Who gains and loses which actions, for each principal and collection. */
export function policyChanges(before, after) {
  const places = new Map();
  const collect = (policy, side) => {
    for (const { principal, collection, actions } of policy.grants) {
      const key = JSON.stringify([principal, collection]);
      if (!places.has(key)) places.set(key, { principal, collection, before: new Set(), after: new Set() });
      actions.forEach((action) => places.get(key)[side].add(action));
    }
  };
  collect(before, "before"); collect(after, "after");
  return [...places.values()].map(({ principal, collection, before: had, after: has }) =>
    ({ principal, collection, gains: [...has].filter((x) => !had.has(x)), loses: [...had].filter((x) => !has.has(x)) }))
    .filter(({ gains, loses }) => gains.length || loses.length);
}

const administers = ({ collection, actions }) => collection === null && actions.includes("admin");
/** What stops a policy from being sent, or undefined. Kasumi refuses each of these. */
export function policyProblem({ grants }) {
  if (grants.some(({ principal }) => !principal.trim())) return "A grant has no principal yet.";
  const idle = grants.find(({ actions }) => !actions.length);
  if (idle) return `The grant for ${idle.principal} allows nothing. Tick a permission or remove it.`;
  return grants.some(administers) ? undefined : "Somebody must have Administer for all collections.";
}
/** Whether this change takes the whole tenant's administration from `principal`. */
export const losesAdmin = (principal, before, after) => [before, after].map(({ grants }) => grants.some((grant) => grant.principal === principal && administers(grant))).join() === "true,false";

/** Every limit that differs: [path, before, after]. */
export function limitChanges(before, after, path = []) {
  return Object.keys(after).flatMap((key) => {
    const [a, b] = [before[key], after[key]], here = [...path, key];
    if (b !== null && typeof b === "object" && !isRaw(b)) return limitChanges(a ?? {}, b, here);
    return text(a) === text(b) ? [] : [[here, a, b]];
  });
}

const KiB = 1024n, MiB = 1024n * KiB, PiB = 1024n ** 5n;
// What Kasumi accepts in any tenant: `validate_limits` in kasumi-engine. Every
// limit is at least 1. A test compares this list with that function.
export const MOST = {
  "history.max_feed_events": 1_000_000n, "history.max_feed_bytes": 512n * MiB, "history.max_archive_segments": 65_536n,
  "atomic.max_operations": 100_000n, "atomic.max_read_assertions": 100_000n, "atomic.max_transaction_bytes": 64n * MiB, "atomic.max_active_transactions": 64n, "atomic.max_reserved_staging_bytes": 512n * MiB, "atomic.max_snapshot_leases": 128n,
  max_document_bytes: MiB, max_batch_operations: 256n, max_batch_bytes: 8n * MiB, max_page_size: 1000n, cursor_ttl_ms: 60_000n, max_result_bytes: 8n * MiB,
};
export const LEAST = { "audit_retention.hot_bytes": 128n * KiB, "audit_retention.archive_bytes": 8n * MiB, max_snapshot_bytes: 4096n };
/** Limits that must be at least as large as another one. */
export const COVERS = { max_batch_bytes: "max_document_bytes", "atomic.max_transaction_bytes": "max_batch_bytes", "atomic.max_reserved_staging_bytes": "atomic.max_transaction_bytes" };
// `validate_limit_budgets`: a larger value may stay, but nobody can set one.
const BUDGETS = { max_snapshot_bytes: PiB, max_mutation_receipt_bytes: PiB, max_lifecycle_intent_bytes: PiB, max_backup_binding_bytes: PiB };
/** Limits that a tenant administrator may see but not change. */
export const FIXED = new Set(["max_target_resolution_bytes"]);

/** The limits that Kasumi would refuse, by path: { most } or { least, of }, where `of` is the limit that sets the bound. */
export function limitProblems(limits, current) {
  const at = (from, path) => { const value = path.split(".").reduce((owner, key) => owner?.[key], from); return value === undefined ? undefined : BigInt(text(value)); };
  const paths = Object.keys(limits).flatMap((key) => limits[key] !== null && typeof limits[key] === "object" && !isRaw(limits[key]) ? Object.keys(limits[key]).map((name) => `${key}.${name}`) : [key]);
  const found = new Map();
  for (const path of paths.filter((path) => !FIXED.has(path))) {
    const value = at(limits, path), most = MOST[path] ?? (value === at(current, path) ? undefined : BUDGETS[path]), least = LEAST[path] ?? 1n, of = COVERS[path], other = of && at(limits, of);
    if (most !== undefined && value > most) found.set(path, { most: String(most) });
    else if (value < least) found.set(path, { least: String(least) });
    else if (other !== undefined && value < other) found.set(path, { least: String(other), of });
  }
  return found;
}

const UNITS = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
/** "64 MiB", "1.5 GiB" or "4096" as a whole number of bytes in digits, or undefined. */
export function parseSize(source) {
  const [, whole, fraction = "", unit = "B"] = /^\s*(\d+)(?:\.(\d+))?\s*([KMGTP]iB|B)?\s*$/i.exec(source) ?? [];
  if (whole === undefined) return undefined;
  const power = UNITS.findIndex((name) => name.toLowerCase() === unit.toLowerCase());
  const scaled = BigInt(whole + fraction) * 1024n ** BigInt(power), divisor = 10n ** BigInt(fraction.length);
  return scaled % divisor === 0n ? String(scaled / divisor) : undefined;
}
/** Digits as the largest unit that states them exactly. */
export function sizeText(digits) {
  if (!/^[1-9]\d*$/.test(digits)) return digits;
  let size = BigInt(digits), unit = 0;
  while (size % 1024n === 0n && unit < UNITS.length - 1) { size /= 1024n; unit++; }
  return unit ? `${size} ${UNITS[unit]}` : digits;
}
