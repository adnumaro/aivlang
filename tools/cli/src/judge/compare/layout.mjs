// Measure what Chromium made wider than the screen, including overflow from generated content.
async (width) => {
  const root = document.documentElement;
  // Reading the viewport first applies media queries and starts any newly needed fonts.
  if (root.clientWidth !== width || !matchMedia("screen").matches) throw Error("the screen size did not take effect");
  await document.fonts.ready;
  const scrollWidth = root.scrollWidth;
  if (scrollWidth <= width) return { scrollWidth };

  // The root's scrollWidth includes decoration clipped off the canvas. When
  // both axes on html are visible, HTML propagates the body's overflow to
  // the viewport unless containment or a missing body box prevents it.
  const html = getComputedStyle(root);
  const body = getComputedStyle(document.body);
  const useBody = html.overflowX === "visible" && html.overflowY === "visible" &&
    html.contain === "none" && body.contain === "none" &&
    body.display !== "none" && body.display !== "contents";
  const viewport = useBody ? body : html;
  if (viewport.overflowX === "hidden" || viewport.overflowX === "clip") return { scrollWidth: width };

  // Only name a part if its own box or its text reaches the measured edge. A table inside
  // a scroller, a fixed panel or a shape inside a drawing can reach just as far by chance.
  const rtl = html.direction === "rtl";
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  let budget = 6000;
  while (budget-- > 0) {
    const node = walk.nextNode();
    if (!node) break;
    const text = node.nodeType === Node.TEXT_NODE;
    const part = text ? node.parentElement : node;
    if (part instanceof SVGElement && (text || !part.matches("svg"))) continue;
    if (text) {
      if (node.length > 20000) continue;
      range.selectNodeContents(node);
    }
    const rect = (text ? range : part).getBoundingClientRect();
    const edge = rtl ? width - rect.left - scrollX : rect.right + scrollX;
    if (rect.height <= 0 || Math.round(edge) !== scrollWidth) continue;
    if (!part.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
    let visible = true;
    for (let e = part; e && e !== document.body; e = e.parentElement) {
      if (--budget < 0) return { scrollWidth };
      const css = getComputedStyle(e);
      if (css.position === "fixed" || ((text || e !== part) && css.overflowX !== "visible")) {
        visible = false;
        break;
      }
    }
    const place = visible && globalThis.aivSource(part);
    if (place && place.length <= 500) return { scrollWidth, place };
  }
  return { scrollWidth };
}
