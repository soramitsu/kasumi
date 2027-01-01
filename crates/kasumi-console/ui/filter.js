// A query filter as rows of conditions, for the filters that fit in rows.

import { canonical, isRaw, parse, print } from "./json.js";

export const OPERATORS = [["eq", "is"], ["ne", "is not"], ["gt", "is more than"], ["gte", "is at least"], ["lt", "is less than"], ["lte", "is at most"],
  ["in", "is one of"], ["nin", "is none of"], ["contains", "has the item"], ["exists", "exists"], ["missing", "does not exist"]];
/** Operators that take no value. */
export const bare = (op) => op === "exists" || op === "missing";
export const many = (op) => op === "in" || op === "nin";
// Kasumi rejects both of a pair in one condition.
const PAIR = { gt: "gte", gte: "gt", lt: "lte", lte: "lt" };

// Decimals are compared as strings, so they are written as text.
const TYPES = { string: "text", string_array: "text", decimal: "text", number: "number", integer: "number", number_array: "number", boolean: "true or false" };
const escaped = (key) => key.replaceAll("~", "~0").replaceAll("/", "~1");
export const pointer = (...keys) => keys.map((key) => `/${escaped(key)}`).join("");

/** The fields a definition names: path to `{type, indexed}`, indexed ones first. */
export function fieldsOf({ indexes = [], schema }) {
  const fields = new Map();
  // A full-text index answers searches, not filters.
  for (const index of indexes) if (!index.text) for (const { path, kind } of index.fields) fields.set(path, { type: TYPES[kind], indexed: true });
  const walk = (node, path) => {
    for (const [key, property] of Object.entries(node?.properties ?? {})) {
      const here = path + pointer(key), type = property?.type === "array" ? property.items?.type : property?.type;
      if (property?.properties) walk(property, here);
      else if (!fields.has(here)) fields.set(here, { type: TYPES[type], indexed: false });
    }
  };
  walk(schema, "");
  return fields;
}

const scalar = (value) => value === null || typeof value !== "object" || isRaw(value);
const json = (source) => { try { return parse(source); } catch { return undefined; } };

/** What was typed, as the JSON value its field holds. */
function value(source, type) {
  const typed = source.trim();
  if (typed === "") throw new Error("Enter a value.");
  if (type === "text") return typed;
  const found = json(typed);
  if (type === "number" && !(found === null || typeof found === "number" || isRaw(found))) throw new Error("This field holds numbers.");
  if (type === "true or false" && !(found === null || typeof found === "boolean")) throw new Error("Enter true or false.");
  if (found === undefined) return typed;
  if (!scalar(found)) throw new Error("Write objects and lists as JSON.");
  return found;
}
// Text that would be read back as something else keeps its quotes.
const shown = (found, type) => typeof found === "string" && (type === "text" || json(found) === undefined) ? found : print(found, 0);

/** Rows `{field, op, value}` as a filter. An error names its row in `row`. */
export function fromRows(rows, fields) {
  const filter = {};
  rows.forEach((row, index) => {
    const name = row.field.trim(), blank = row.value.trim() === "";
    if (!name && blank) return;
    try {
      if (!name) throw new Error("Choose a field.");
      const field = name.startsWith("/") ? name : `/${name}`, type = fields.get(field)?.type;
      const op = bare(row.op) ? "exists" : row.op;
      const operand = bare(row.op) ? row.op === "exists" : many(op) ? row.value.split(",").map((part) => value(part, type)) : value(row.value, type);
      const known = filter[field];
      if (known && (op in known || PAIR[op] in known)) (filter.and ??= []).push({ [field]: { [op]: operand } });
      else (filter[field] ??= {})[op] = operand;
    } catch (error) { throw Object.assign(error, { row: index }); }
  });
  for (const [key, condition] of Object.entries(filter)) if (key !== "and" && "eq" in condition && Object.keys(condition).length === 1) filter[key] = condition.eq;
  return filter;
}

/** A filter as rows, or undefined when rows would not mean exactly the same. */
export function toRows(filter, fields) {
  const rows = [];
  const read = (part) => {
    for (const [key, condition] of Object.entries(part)) {
      if (key === "and") { condition.forEach(read); continue; }
      const type = fields.get(key)?.type;
      for (const [op, operand] of Object.entries(scalar(condition) ? { eq: condition } : condition)) {
        if (op !== "exists" && !OPERATORS.some(([name]) => name === op)) throw new Error(`rows have no operator ${op}`);
        if (op === "exists") rows.push({ field: key, op: operand ? "exists" : "missing", value: "" });
        else rows.push({ field: key, op, value: many(op) ? operand.map((x) => shown(x, type)).join(", ") : shown(operand, type) });
      }
    }
  };
  try {
    read(filter);
    return canonical(fromRows(rows, fields)) === canonical(filter) ? rows : undefined;
  } catch { return undefined; }
}
