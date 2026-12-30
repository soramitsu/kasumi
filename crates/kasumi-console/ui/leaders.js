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
 * Who leads, when the chosen node does not answer: the first leader that one of
 * the others names. One that has not noticed yet still names the lost node.
 */
export async function survivor(nodes, lost, ask) {
  const others = nodes.map(node).filter((id) => id !== null && id !== node(lost));
  try {
    return await Promise.any(others.map(async (id) => {
      const leader = node(await ask(id));
      if (leader === null || leader === node(lost)) throw new Error("no new leader yet");
      return leader;
    }));
  } catch { return null; }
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

const GROUP = { to: "the leader of the group it changes: Control's with a Control identity, the tenant's with a tenant identity", leader: "leader" };
const CONTROL = { to: "the node that leads Control, with a Control identity", leader: "control_leader" };
/** The initial fields and destination for each cluster command. */
export const COMMANDS = {
  add_learner: { ...GROUP, fields: { node_id: 2 } },
  change_membership: { ...GROUP, fields: { voters: [1, 2, 3] } },
  publish_membership: { ...CONTROL, to: "the node that leads Control, with the tenant's identity", fields: { voters: [1, 2, 3] } },
  publish_data_membership: {
    ...CONTROL,
    fields: { tenant: "", incarnation: "00000000-0000-4000-8000-000000000000", previous_voters: [1], voters: [1, 2, 3] },
  },
  approve_peer_pool: { ...CONTROL, fields: { expected_topology_version: 1 } },
  approve_tenant: { ...CONTROL, fields: { tenant: "" } },
  prepare_tenant: { to: "each node that will host the tenant, with a Control identity", fields: { tenant: "" } },
  initialize_tenant: { to: "the initial voter with the lowest ID, with a Control identity", fields: { tenant: "" } },
  activate_tenant: { ...CONTROL, fields: { tenant: "", expected_topology_version: 1 } },
};

/** The leader a cluster command needs, or null when who leads does not decide it. */
export const commandLeader = (name, status) => status[COMMANDS[name].leader] ?? null;
