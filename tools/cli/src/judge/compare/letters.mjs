// The contrast of texts whose background the styles alone do not give: over a gradient, in a box
// with a shadow, in a translucent part. One picture has the page without letters, the next one has
// a stroke in the color of each text right behind where its letters were, and the last one has the
// letters on that stroke. It runs in an empty tab, so no page has a hand in it.
async ({ bare, plain, inked, marked, texts, scale, least }) => {
  const read = async (text) => {
    const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes]), { colorSpaceConversion: "none", premultiplyAlpha: "none" });
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext("2d", { willReadFrequently: true });
    context.drawImage(image, 0, 0);
    return context.getImageData(0, 0, image.width, image.height);
  };
  const [ink, letters] = [await read(inked), await read(marked)];
  // With the shadows of the texts and, if there are any, without them. A shadow can help to read a
  // text or stand in the same color under it, so the better of both counts.
  const papers = [await read(bare), ...(plain ? [await read(plain)] : [])];
  // Relative luminance in sRGB, as in page.mjs.
  const linear = Float64Array.from({ length: 256 }, (_, n) => (n / 255 <= 0.04045 ? n / 255 / 12.92 : ((n / 255 + 0.055) / 1.055) ** 2.4));
  const light = ({ data }, at) => 0.2126 * linear[data[at]] + 0.7152 * linear[data[at + 1]] + 0.0722 * linear[data[at + 2]];
  const name = ({ data }, at) => "#" + [...data.slice(at, at + 3)].map((n) => n.toString(16).padStart(2, "0")).join("");
  return texts.map(({ rects, free }) => {
    const seen = [];
    let most = 0;
    for (const [left, top, width, height] of rects.map((rect) => rect.map((n) => n * scale))) {
      // A pixel at the edge of a box has a part of what is around it.
      for (let y = Math.max(0, Math.ceil(top)); y < Math.min(ink.height, Math.floor(top + height)); y++) {
        for (let x = Math.max(0, Math.ceil(left)); x < Math.min(ink.width, Math.floor(left + width)); x++) {
          const at = (y * ink.width + x) * 4;
          const change = Math.max(...[0, 1, 2].map((n) => Math.abs(letters.data[at + n] - ink.data[at + n])));
          if (!change) continue;
          most = Math.max(most, change);
          seen.push([at, change]);
        }
      }
    }
    // Something covers the text, or somebody has to scroll first.
    if (!seen.length) return null;
    // The pixels that a letter covers by half or more, without its soft edge.
    const all = seen.filter(([, change]) => change >= most / 2).map(([at]) => {
      const own = light(ink, at);
      const told = papers.map((paper) => {
        const behind = light(paper, at);
        return { ratio: (Math.max(own, behind) + 0.05) / (Math.min(own, behind) + 0.05), color: name(ink, at), background: name(paper, at) };
      });
      return told.reduce((one, two) => (two.ratio > one.ratio ? two : one));
    });
    // Behind a gradient or an image some letters stand worse than others. One pixel says nothing.
    all.sort((one, two) => one.ratio - two.ratio);
    const told = all[Math.floor(all.length / 20)];
    return free || told.ratio >= least ? told : null;
  });
}
