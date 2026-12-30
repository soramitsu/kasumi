// Calls to the console process, which makes the real call to Kasumi.

import { parse, print } from "./json.js";

const HEADER = "x-kasumi-console";
const KEY = "kasumi-console-token";

/** Take the token out of the address bar, so it is not left in the history. */
export function takeToken() {
  const found = /^#([0-9a-f]{64})$/.exec(location.hash);
  if (found) {
    sessionStorage.setItem(KEY, found[1]);
    history.replaceState(null, "", "#/overview");
  }
  return sessionStorage.getItem(KEY) !== null;
}

export class Failure extends Error {
  constructor({ code, message, outcome, leader_node_id }) {
    super(message);
    Object.assign(this, { code, outcome, leader: leader_node_id });
  }
}

/** Every change this page asked for, newest first. */
export const activity = [];
let running = 0;
addEventListener("beforeunload", (event) => { if (running) event.preventDefault(); });

async function send(path, body, writes) {
  let response, reply;
  try {
    response = await fetch(path, {
      method: body === undefined ? "GET" : "POST",
      headers: { [HEADER]: sessionStorage.getItem(KEY) ?? "" },
      body: body === undefined ? undefined : print(body, 0),
    });
    reply = parse(await response.text());
  } catch {
    throw new Failure({ code: "CONSOLE_STOPPED", outcome: writes ? "unknown" : null,
      message: "the console process did not answer. Check the terminal where you started it" });
  }
  if (!response.ok) throw new Failure(reply.error);
  return reply;
}

export const state = () => send("/api/state");
export const addInstance = async (path) => (await send("/api/instances/add", { path })).result;
export const removeInstance = async (instance) => (await send("/api/instances/remove", { instance })).result;

async function call(target, operation, input, writes) {
  const { instance, identity, node } = target;
  try { return (await send("/api/call", { instance, identity, node, operation, input }, writes)).result; }
  // The leader Kasumi names can be the node that refused.
  catch (error) { throw Object.assign(error, { node, target }); }
}

export const read = (target, operation, input = null) => call(target, operation, input, false);

export async function write(target, operation, input = null) {
  const entry = { at: Date.now(), operation, identity: target.identity, node: target.node, outcome: "running" };
  activity.unshift(entry);
  running++;
  dispatchEvent(new Event("activity"));
  try {
    const result = await call(target, operation, input, true);
    entry.outcome = "applied";
    return result;
  } catch (error) {
    entry.outcome = error.outcome ?? "not_applied";
    entry.error = `${error.code}: ${error.message}`;
    throw error;
  } finally {
    entry.took = Date.now() - entry.at;
    running--;
    dispatchEvent(new Event("activity"));
  }
}
