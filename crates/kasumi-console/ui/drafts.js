// Edits that are not saved yet. They stay while the operator looks at another
// page or switches to the node that can save them, and go with the tab.

const kept = new Map();

export const draft = (key) => kept.get(key);
export const any = () => kept.size > 0;
/** Whether something under `key` is unsaved, such as one collection of a page. */
export const has = (key) => [...kept.keys()].some((k) => k === key || k.startsWith(`${key}/`));

/** Keep an edit, or forget it when there is no value. */
export function keep(key, value) {
  const before = kept.has(key);
  if (value === undefined) kept.delete(key); else kept.set(key, value);
  if (before !== kept.has(key)) dispatchEvent(new Event("drafts"));
}
