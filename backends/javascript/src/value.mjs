// The first use of a value computes it, and every later one reads it.
let last = null;

export const once = (module, name, compute) => {
  const own = { module, name, open: false, before: null };
  let use = () => {
    if (own.open) throw new Error(needsItself(own));
    own.open = true;
    own.before = last;
    last = own;
    try {
      const value = compute();
      use = () => value;
      return value;
    } finally {
      // No call here, because the stack can be full.
      own.open = false;
      last = own.before;
    }
  };
  return () => use();
};

// The same sentence as in aiv_value.erl.
const needsItself = first => {
  const circle = [];
  for (let own = last; own !== first; own = own.before) circle.unshift(own);
  circle.unshift(first);
  const main = circle.every(own => own.module === "main");
  const names = circle.map(own => main ? own.name : `${own.module}.${own.name}`);
  if (names.length === 1) return `${names[0]} needs itself, so it cannot be computed. Remove this use.`;
  const each = names.map((name, i) => `${name} needs ${names[(i + 1) % names.length]}`);
  const none = names.length === 2 ? "neither" : "none of them";
  return `${each.slice(0, -1).join(", ")}, and ${each.at(-1)}, so ${none} can be computed. Remove one of these uses.`;
};
