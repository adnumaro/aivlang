// Numbers as on the Erlang virtual machine. An infinite Float stops the program, a zero with a
// sign is another Float than one without, and an Int has no zero with a sign.
class TooLarge extends Error {}

export const int = n => n + 0;

export const finite = x => {
  if (!Number.isFinite(x)) throw new TooLarge("A Float got too large.");
  return x;
};

// The result of a division by zero is that zero.
export const divide = (a, b) => b === 0 ? b : finite(a / b);

// A condition where a Float gets too large does not hold.
export const holds = condition => {
  try {
    return condition();
  } catch (error) {
    if (error instanceof TooLarge) return false;
    throw error;
  }
};

// Values of Aiv have no cycles. A long list must not fill the stack, so no function calls itself.
export const equal = (left, right) => {
  const rest = [left, right];
  while (rest.length > 0) {
    const b = rest.pop();
    const a = rest.pop();
    if (Object.is(a, b)) continue;
    if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
    const kind = Object.getPrototypeOf(a);
    if (kind !== Object.getPrototypeOf(b)) return false;
    if (typeof kind?.equals === "function") {
      if (kind.equals.call(a, b)) continue;
      return false;
    }
    const keys = Object.keys(a);
    if (keys.length !== Object.keys(b).length) return false;
    for (const key of keys) rest.push(a[key], b[key]);
  }
  return true;
};
