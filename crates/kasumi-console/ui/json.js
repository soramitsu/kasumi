// Kasumi keeps the exact text of every JSON number. JavaScript numbers do not,
// so a number that would change is carried as raw JSON instead.

export const supported = typeof JSON.rawJSON === "function";

export function parse(text) {
  return JSON.parse(text, (key, value, context) =>
    typeof value === "number" && String(value) !== context.source ? JSON.rawJSON(context.source) : value);
}

export function print(value, indent = 2) {
  return JSON.stringify(value, null, indent);
}

export const isRaw = (value) => JSON.isRawJSON(value);
export const copy = (value) => parse(print(value, 0));

/** A scalar as text, without quotes; anything else as compact JSON. */
export function text(value) {
  if (value === undefined) return "";
  return typeof value === "string" ? value : print(value, 0);
}

/** For drawing and comparing sizes only: may round. */
export function number(value) {
  if (value === null || value === undefined) return NaN;
  return Number(isRaw(value) ? value.rawJSON : value);
}

/** Object members in a fixed order, so equal values print equally. */
export function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join()}]`;
  if (value === null || typeof value !== "object" || isRaw(value)) return print(value, 0);
  return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join()}}`;
}

/** Lines of `before` and `after`, each marked " ", "-" or "+". */
export function diff(before, after) {
  const a = before.split("\n"), b = after.split("\n");
  let head = 0, tail = 0;
  while (head < a.length && head < b.length && a[head] === b[head]) head++;
  while (tail < a.length - head && tail < b.length - head && a.at(-1 - tail) === b.at(-1 - tail)) tail++;
  const x = a.slice(head, a.length - tail), y = b.slice(head, b.length - tail);
  const same = (line) => [" ", line];
  const lines = a.slice(0, head).map(same);
  if (x.length * y.length > 4e6) {
    lines.push(...x.map((line) => ["-", line]), ...y.map((line) => ["+", line]));
  } else {
    // Longest common subsequence, from the end.
    const width = y.length + 1, table = new Uint32Array((x.length + 1) * width);
    for (let i = x.length - 1; i >= 0; i--) {
      for (let j = y.length - 1; j >= 0; j--) {
        table[i * width + j] = x[i] === y[j]
          ? table[(i + 1) * width + j + 1] + 1
          : Math.max(table[(i + 1) * width + j], table[i * width + j + 1]);
      }
    }
    let i = 0, j = 0;
    while (i < x.length || j < y.length) {
      if (i < x.length && j < y.length && x[i] === y[j]) { lines.push([" ", x[i]]); i++; j++; }
      else if (j === y.length || (i < x.length && table[(i + 1) * width + j] >= table[i * width + j + 1])) lines.push(["-", x[i++]]);
      else lines.push(["+", y[j++]]);
    }
  }
  return lines.concat(a.slice(a.length - tail).map(same));
}
