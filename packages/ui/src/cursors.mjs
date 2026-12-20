// One disposable view per editor. All decorations are siblings of the form.
const aivCursorViews = new WeakMap();

function aivCursors(form, peers) {
  aivCursorViews.get(form)?.();
  aivCursorViews.delete(form);
  if (!peers.length) return;

  const controls = new Map();
  for (const field of form.querySelectorAll('input[type="text"], input:not([type]), textarea')) {
    controls.set(field.name, field);
  }
  const groups = new Map();
  for (const { user, field, start, end } of peers) {
    const control = controls.get(field);
    if (!control || typeof user !== "string" || !/^[0-9a-f]{1,64}$/i.test(user) ||
        !Number.isSafeInteger(start) || !Number.isSafeInteger(end) || start < 0 || end < start) continue;
    if (!groups.has(control)) groups.set(control, []);
    const color = "aiv-color-" + (parseInt(user.slice(-6), 16) % 6);
    const position = start === end ? "position " + start : "selection " + start + "–" + end;
    groups.get(control).push({ user, start, end, color, position });
  }
  if (!groups.size) return;

  function span(parent, name) {
    const node = document.createElement("span");
    node.className = name;
    parent.append(node);
    return node;
  }

  const view = document.createElement("div");
  view.className = "aiv-peers";
  view.setAttribute("role", "group");
  view.setAttribute("aria-label", "Shared cursors");
  const layers = new Map();
  for (const [control, cursors] of groups) {
    layers.set(control, span(view, "aiv-cursors"));
    for (const peer of cursors) {
      peer.badge = span(view, "aiv-peer-label " + peer.color);
      const label = control.labels?.[0]?.textContent || control.name;
      peer.badge.textContent = "Writer " + peer.user.slice(-6).toUpperCase() + " · " + label + " · " + peer.position;
    }
  }
  Element.prototype.after.call(form, view);

  function place(node, left, top, width, height) {
    node.style.left = left + "px";
    node.style.top = top + "px";
    node.style.width = width + "px";
    node.style.height = height + "px";
  }

  function draw(control, cursors, origin) {
    const layer = layers.get(control);
    layer.replaceChildren();
    // Closed disclosures may retain geometry even though their content is hidden.
    const visible = !control.closest("details:not([open])") && control.clientWidth > 0 && control.clientHeight > 0;
    // Expose the legend to assistive technology only when it has no matching graphic.
    for (const peer of cursors) peer.badge.setAttribute("aria-hidden", String(visible));
    if (!visible) return;
    const box = control.getBoundingClientRect();
    const area = control.localName === "textarea";
    const style = getComputedStyle(control);
    // Textarea client geometry excludes the scrollbar. In Chromium an input's
    // client box also excludes padding, so derive its padding box from borders.
    const left = area ? control.clientLeft : parseFloat(style.borderLeftWidth);
    const top = area ? control.clientTop : parseFloat(style.borderTopWidth);
    const width = area ? control.clientWidth : box.width - left - parseFloat(style.borderRightWidth);
    const height = area ? control.clientHeight : box.height - top - parseFloat(style.borderBottomWidth);
    place(layer, box.left - origin.left + left, box.top - origin.top + top, width, height);

    // Measure the native text layout without moving the editor's selection.
    // Range indexes text nodes in UTF-16, just like selectionStart/End.
    const mirror = span(layer, "aiv-mirror");
    mirror.style.font = style.font;
    mirror.style.lineHeight = style.lineHeight;
    mirror.style.letterSpacing = style.letterSpacing;
    mirror.style.direction = style.direction;
    mirror.style.paddingLeft = style.paddingLeft;
    mirror.style.paddingRight = style.paddingRight;
    mirror.style.paddingTop = area ? style.paddingTop :
      (height - parseFloat(style.lineHeight)) / 2 + "px";
    mirror.style.whiteSpace = area ? "pre-wrap" : "pre";
    const value = control.value;
    // Materialize the final empty line so a collapsed Range has a rectangle.
    mirror.textContent = !value || value.endsWith("\n") ? value + "\u200b" : value;
    const text = mirror.firstChild;
    const range = document.createRange();
    const bounds = layer.getBoundingClientRect();
    const x = bounds.left + control.scrollLeft;
    const y = bounds.top + control.scrollTop;
    const marks = document.createDocumentFragment();
    for (const peer of cursors) {
      // Local unsubmitted text may be shorter than the saved projection.
      range.setStart(text, Math.min(peer.start, value.length));
      range.setEnd(text, Math.min(peer.end, value.length));
      if (!range.collapsed) {
        for (const rect of range.getClientRects()) {
          if (rect.bottom <= y || rect.top >= y + bounds.height) continue;
          const selection = span(marks, "aiv-selection " + peer.color);
          place(selection, rect.left - x, rect.top - y, Math.max(rect.width, 2), rect.height);
        }
      }
      range.collapse(false);
      const rect = range.getBoundingClientRect();
      const caret = span(marks, "aiv-cursor " + peer.color);
      caret.dataset.aivPeer = peer.user;
      caret.setAttribute("role", "img");
      caret.setAttribute("aria-label", "User " + peer.user + ", field " + control.name + ", " + peer.position);
      place(caret, rect.left - x - 1, rect.top - y, 2, rect.height);
    }
    mirror.remove();
    layer.append(marks);
  }

  let frame = 0;
  function paint() {
    frame = 0;
    const origin = view.getBoundingClientRect();
    for (const [control, cursors] of groups) draw(control, cursors, origin);
  }
  function schedule() {
    if (!frame) frame = requestAnimationFrame(paint);
  }
  const events = new AbortController();
  const options = { capture: true, passive: true, signal: events.signal };
  form.addEventListener("scroll", schedule, options);
  form.addEventListener("input", schedule, options);
  form.addEventListener("toggle", schedule, options);
  window.addEventListener("resize", schedule, options);
  const observer = new ResizeObserver(schedule);
  observer.observe(form);
  for (const control of groups.keys()) observer.observe(control);
  aivCursorViews.set(form, () => {
    events.abort();
    observer.disconnect();
    if (frame) cancelAnimationFrame(frame);
    view.remove();
  });
  paint();
}
