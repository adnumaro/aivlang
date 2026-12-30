// The same isolated world keeps the actual elements across Tab presses. No id, name or
// text has to be unique. A focus style may change which elements a later query would find.
async (what) => {
  const place = (e) => {
    const source = globalThis.aivSource(e);
    if (source && source.length <= 500) return source;
  };
  const visible = (e) => !e.matches(":disabled") && !e.closest('[inert], [aria-disabled=true], [aria-hidden=true]') &&
    e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  if (what === "start") {
    if (innerWidth !== 1280 || innerHeight !== 800) throw Error("the keyboard viewport did not take effect");
    await document.fonts.ready;
    const native = "a[href], button, summary, input:not([type=hidden]), select, textarea";
    const ownKeys = "input:is([type=date],[type=time],[type=datetime-local],[type=month],[type=week],[type=file],[type=range],[type=color]), [role], [aria-activedescendant]";
    const widget = "[role=menu], [role=menubar], [role=combobox], [role=tablist], [role=toolbar], [role=grid], [role=listbox], [role=tree], [role=treegrid], [aria-activedescendant]";
    const pending = new Set();
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT);
    let radios = 0, special = 0, count = 0;
    let e;
    while ((e = walk.nextNode()) && ++count <= 6000) {
      if (!e.matches(native + ", [tabindex], [role=button], [role=tab], [role=menuitem], [role=switch], [role=radio]")) continue;
      if (!visible(e) || !e.getClientRects().length) continue;
      if (e.matches("input[type=radio], [role=radio]")) radios++;
      else if (!e.matches(native) || e.matches(ownKeys) || e.closest(widget)) special++;
      else pending.add(e);
    }
    globalThis.aivKeyboard = { pending, controls: pending.size, radios, special, limited: !!e, boxes: 0, outside: [] };
    return pending.size === 0;
  }
  const { pending, controls, radios, special, limited, boxes, outside } = globalThis.aivKeyboard;
  if (what === "finish") {
    delete globalThis.aivKeyboard;
    const partial = limited || boxes < controls || radios + special > 0;
    return { controls, reached: controls - pending.size, boxes, radios, special, partial, pendingPlace: place(pending.values().next().value), outside };
  }

  const e = document.activeElement;
  if (!e || e === document.body || e === document.documentElement) return true;
  if (!pending.delete(e)) return false;
  // A label or another part may be what the person sees. Only report an isolated native box
  // wholly outside the viewport. This says nothing about overlap, contrast or focus rings.
  const inside = (r) => r.right > 0 && r.bottom > 0 && r.left < innerWidth && r.top < innerHeight;
  const box = () => {
    if (e !== document.activeElement || !e.matches(":focus-visible") || !visible(e)) return;
    if (e.labels?.length || e.firstElementChild || e.hasAttribute("aria-labelledby")) return;
    const [r, more] = e.getClientRects();
    if (!r || more || r.width < 2 || r.height < 2) return;
    if (inside(r)) return false;
    if (["::before", "::after"].some((part) => getComputedStyle(e, part).content !== "none")) return;
    const text = document.createRange();
    text.selectNodeContents(e);
    if (inside(text.getBoundingClientRect())) return;
    return [r.left, r.top, r.width, r.height, scrollX, scrollY];
  };
  const first = box();
  if (first === false) globalThis.aivKeyboard.boxes++;
  if (first) {
    await document.fonts.ready;
    for (let frame = 0; frame < 2; frame++) {
      const painted = await new Promise((resolve) => {
        const timer = setTimeout(() => resolve(false), 200);
        requestAnimationFrame(() => { clearTimeout(timer); resolve(true); });
      });
      if (!painted) {
        globalThis.aivKeyboard.limited = true;
        return true;
      }
      const next = box();
      if (!next || next.some((n, i) => n !== first[i])) return !pending.size;
    }
    const [left, top, width, height] = first;
    globalThis.aivKeyboard.boxes++;
    outside.push({ tag: e.localName, place: place(e), left, top, width, height });
  }
  return !pending.size;
}
