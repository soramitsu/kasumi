// Who leads, and what that means for a backup.

import { number } from "./json.js";

const node = (id) => (id === null || id === undefined ? null : number(id));
const known = (id, name) => (id === null ? `no leader of ${name} is known` : `node ${id} leads ${name}`);

/** The member to offer after a refusal: the one Kasumi named, unless it refused. */
export function elsewhere(members, leader, current) {
  const wanted = node(leader);
  return wanted === null || wanted === node(current) ? undefined : members.find((m) => node(m.node) === wanted);
}

/**
 * What a tenant's status says about creating or aborting a backup. Where the
 * same nodes host the tenant and Control, that takes one node that leads both.
 *
 *   ready  nothing stands in the way, as far as this answer shows
 *   move   another node leads both: `leader` is its ID
 *   wait   no node leads both
 *
 * Status is what one node last heard, and it does not say whether Control has
 * nodes of its own. Use this to explain, never to block.
 */
export function backupLeaders(status) {
  if (status.mode === "standalone") return { state: "ready" };
  const here = node(status.node_id), tenant = node(status.leader), control = node(status.control_leader);
  const voters = (status.raft_voters ?? []).map(node);
  // A Control leader that is not one of the tenant's voters belongs to a
  // Control group on other nodes, which this rule is not about.
  if (tenant === here && control !== null && voters.length > 0 && !voters.includes(control)) return { state: "ready" };
  if (tenant !== null && tenant === control) return tenant === here ? { state: "ready" } : { state: "move", leader: tenant, text: `Node ${tenant} leads this tenant and Control.` };
  const text = `${known(tenant, "this tenant")} and ${known(control, "Control")}.`;
  return { state: "wait", text: text[0].toUpperCase() + text.slice(1) };
}

/** What can be done with a backup session, given its status or the failure to read it. */
export function sessionActions(status) {
  if (status === undefined || status === "reading") return [];
  // Without a readable state the session may or may not exist. Sending the same
  // ID again is how Kasumi settles that, and it cannot start a second backup.
  if (status instanceof Error) return ["again"];
  if (status.outcome === null) return ["finish", "abort"];
  return status.outcome.outcome === "complete" ? ["verify"] : ["cleanup"];
}
