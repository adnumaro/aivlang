// Stretch the words a person can see at this width. This tests a longer phrase with spaces,
// not an unbroken identifier, form data, a translation or text hidden inside a drawing.
async (width, measure) => {
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  const words = [];
  for (let seen = 0; seen < 6000 && words.length < 256; seen++) {
    const node = walk.nextNode();
    if (!node) break;
    if (node.nodeType !== Node.TEXT_NODE || node.length > 2000 || !/[\p{L}\p{N}]/u.test(node.data)) continue;
    const owner = node.parentElement;
    if (owner.closest("script, style, textarea, select, svg, [aria-hidden=true]")) continue;
    if (!owner.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
    words.push([node, node.data]);
  }

  // An isolated world shares the DOM. Even a failed measurement must leave the next one
  // with the original words. No form is submitted and no text is returned to the Kit.
  try {
    for (const [node] of words) node.appendData(" More information about this item and the steps to take before continuing.");
    return await measure(width);
  } finally {
    for (const [node, original] of words) node.data = original;
  }
}
