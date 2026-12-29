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
    else if (group.quorum === false) found.push(["bad", `${group.tenant} has no quorum. Check that enough of its nodes are running.`]);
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

/** What stops a policy from being sent, or undefined. */
export const policyProblem = ({ grants }) => grants.some(({ principal }) => !principal.trim()) ? "A grant has no principal yet." : undefined;

/** Every limit that differs: [path, before, after]. */
export function limitChanges(before, after, path = []) {
  return Object.keys(after).flatMap((key) => {
    const [a, b] = [before[key], after[key]], here = [...path, key];
    if (b !== null && typeof b === "object" && !isRaw(b)) return limitChanges(a ?? {}, b, here);
    return text(a) === text(b) ? [] : [[here, a, b]];
  });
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
