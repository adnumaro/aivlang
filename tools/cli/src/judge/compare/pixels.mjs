// Counts the pixels that differ between two pictures and says which parts are at fault. It runs
// in an empty tab of the browser that draws the application, so no design has a hand in it.
async ({ design, page, seams, rest, soft, wanted, given, before, from = [0, 0], scale = 1, near = 0 }) => {
  const read = async (text) => {
    const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes]), { colorSpaceConversion: "none", premultiplyAlpha: "none" });
    const canvas = new OffscreenCanvas(image.width, image.height);
    const context = canvas.getContext("2d", { willReadFrequently: true });
    context.drawImage(image, 0, 0);
    return context.getImageData(0, 0, image.width, image.height);
  };
  if (page === undefined) {
    const { width, height } = await read(design);
    return { width, height };
  }
  const [a, b] = [await read(design), await read(page)];
  // The same design with its sentences in pieces, as its tool draws them. Either is right.
  const pieces = seams && (await read(seams));
  // Both sides without the mouse and the keyboard. What differs there already is no news.
  const still = rest && [await read(rest[0]), await read(rest[1])];
  const off = (one, two, x, y) => {
    if (x >= one.width || x >= two.width || y >= one.height || y >= two.height) return 255;
    const [i, j] = [(y * one.width + x) * 4, (y * two.width + x) * 4];
    return Math.max(Math.abs(one.data[i] - two.data[j]), Math.abs(one.data[i + 1] - two.data[j + 1]), Math.abs(one.data[i + 2] - two.data[j + 2]));
  };
  const [width, height] = [Math.max(a.width, b.width), Math.max(a.height, b.height)];
  // How far a pixel is from what stands at its place in the other picture. A picture that another
  // program made has other edges on its letters, so with `near` a pixel only has to lie between
  // the darkest and the lightest of the neighbours of that place.
  const distance = (one, two, x, y) => {
    let far = 0;
    for (let color = 0; color < 3; color++) {
      const own = one.data[(y * one.width + x) * 4 + color];
      let [low, high] = [255, 0];
      for (let j = Math.max(0, y - near); j <= Math.min(two.height - 1, y + near); j++) {
        for (let i = Math.max(0, x - near); i <= Math.min(two.width - 1, x + near); i++) {
          const other = two.data[(j * two.width + i) * 4 + color];
          low = Math.min(low, other);
          high = Math.max(high, other);
        }
      }
      far = Math.max(far, low - own, own - high);
    }
    return far;
  };
  const CELL = 8;
  const SPOT = 32;
  const across = Math.ceil(width / CELL);
  // A drawing in a file has slightly other edges than the same one in the page. So a pixel inside
  // an image may be a little off, and any other has to be the same.
  const slack = new Uint8Array(width * height);
  for (const part of [...(wanted ?? []), ...(given ?? [])]) {
    if (part.kind !== "image" && !part.css["background-image"]?.includes("url(")) continue;
    const [x, y, w, h] = part.box.map((n, i) => (n - (from[i] ?? 0)) * scale);
    for (let down = Math.max(0, Math.floor(y) - 1); down < Math.min(height, y + h + 1); down++) {
      slack.fill(soft, down * width + Math.max(0, Math.floor(x) - 1), down * width + Math.max(0, Math.min(width, Math.ceil(x + w) + 1)));
    }
  }
  const cells = new Uint32Array(across * Math.ceil(height / CELL));
  const peaks = new Uint8Array(cells.length);
  const differs = new Uint8Array(width * height);
  let pixels = 0;
  let most = 0;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      let apart = off(a, b, x, y);
      if (near && apart && x < a.width && x < b.width && y < a.height && y < b.height) apart = Math.max(distance(a, b, x, y), distance(b, a, x, y));
      if (apart && pieces) apart = Math.min(apart, off(pieces, b, x, y));
      if (apart && still && off(still[0], still[1], x, y)) continue;
      if (apart <= slack[y * width + x]) continue;
      pixels++;
      differs[y * width + x] = 1;
      most = Math.max(most, apart);
      const cell = Math.floor(y / CELL) * across + Math.floor(x / CELL);
      cells[cell]++;
      peaks[cell] = Math.max(peaks[cell], apart);
    }
  }

  // Cells that lie at most two apart are one region.
  const regions = [];
  const left = new Set();
  cells.forEach((count, at) => count && left.add(at));
  for (const start of left) {
    left.delete(start);
    const open = [start];
    const region = { x0: Infinity, y0: Infinity, x1: 0, y1: 0, pixels: 0, most: 0 };
    while (open.length) {
      const at = open.pop();
      const [x, y] = [at % across, Math.floor(at / across)];
      region.pixels += cells[at];
      region.most = Math.max(region.most, peaks[at]);
      [region.x0, region.y0] = [Math.min(region.x0, x), Math.min(region.y0, y)];
      [region.x1, region.y1] = [Math.max(region.x1, x), Math.max(region.y1, y)];
      for (let down = -2; down <= 2; down++) {
        for (let right = -2; right <= 2; right++) {
          const next = at + down * across + right;
          if (x + right >= 0 && x + right < across && left.delete(next)) open.push(next);
        }
      }
    }
    const box = [region.x0, region.y0, region.x1 - region.x0 + 1, region.y1 - region.y0 + 1].map((n, i) => (n * CELL) / scale + (from[i] ?? 0));
    regions.push({ box, pixels: region.pixels, most: region.most });
  }
  // The corner of a round box has other edges if its parts are cut and not round themselves.
  // Nobody sees such a spot.
  const faint = (region) => region.pixels <= SPOT && region.most <= SPOT;
  for (const region of regions.filter(faint)) pixels -= region.pixels;
  regions.splice(0, regions.length, ...regions.filter((region) => !faint(region)).sort((one, two) => two.pixels - one.pixels));
  const answer = { pixels, most, sizes: [[a.width, a.height], [b.width, b.height]], regions: regions.slice(0, 5), more: Math.max(0, regions.length - 5), found: [] };
  if (!pixels || !given) return answer;

  // What the mouse or the keyboard changes on each side. Only that can be the difference, because
  // without them both sides were the same.
  if (before) {
    const named = (parts) => {
      const met = new Map();
      return parts.map((part) => {
        const name = `${part.kind} ${part.tag} ${part.text}`;
        met.set(name, (met.get(name) ?? 0) + 1);
        return [`${name} ${met.get(name)}`, part];
      });
    };
    const changes = (old, now) => {
      const all = new Set();
      const was = new Map(named(old));
      for (const [name, part] of named(now)) {
        const css = was.get(name)?.css ?? (part.kind === "ring" ? {} : part.css);
        for (const [key, value] of Object.entries(part.css)) if (css[key] !== value) all.add(`${key} ${value}`);
      }
      return all;
    };
    const [there, here] = [changes(before[0], wanted), changes(before[1], given)];
    const only = (one, two) => [...one].filter((change) => !two.has(change)).slice(0, 4);
    const ring = (parts) => parts.find((part) => part.kind === "ring")?.exact;
    const sizes = [ring(wanted), ring(given)];
    answer.found = [{ what: "touch", design: only(there, here), page: only(here, there), pixels, sizes: sizes.every(Boolean) && sizes[0].join() !== sizes[1].join() ? sizes : null }];
    return answer;
  }

  const meets = (one, two) => one[0] < two[0] + two[2] && two[0] < one[0] + one[2] && one[1] < two[1] + two[3] && two[1] < one[1] + one[3];
  const wide = ([x, y, w, h]) => [x - 2, y - 2, w + 4, h + 4];
  const inside = (box) => regions.some((region) => meets(wide(box), region.box));
  // A box lies under many other things. It is at fault only if a fair part of its area differs, or
  // half of one of its edges.
  const guilty = (part) => {
    if (part.kind !== "box") return inside(part.box);
    const [x0, y0, w, h] = part.box.map((n, i) => (n - (from[i] ?? 0)) * scale);
    const [left, top] = [Math.max(0, Math.round(x0)), Math.max(0, Math.round(y0))];
    const [right, bottom] = [Math.min(width, Math.round(x0 + w)), Math.min(height, Math.round(y0 + h))];
    if (right <= left || bottom <= top) return false;
    const share = (l, t, r, b) => {
      let count = 0;
      for (let y = Math.max(0, t); y < Math.min(height, b); y++) for (let x = Math.max(0, l); x < Math.min(width, r); x++) count += differs[y * width + x];
      return count / Math.max(1, (r - l) * (b - t));
    };
    const edges = [[left, top, right, top + 1], [left, bottom - 1, right, bottom], [left, top, left + 1, bottom], [right - 1, top, right, bottom]];
    return share(left, top, right, bottom) > 0.2 || edges.some((edge) => share(...edge) > 0.5);
  };
  const apart = (one, two) => Math.hypot(one[0] - two[0], one[1] - two[1]) + Math.hypot(one[2] - two[2], one[3] - two[3]);
  const place = ([x, y, w, h], [px, py, pw, ph]) => Math.max(Math.abs(x - px), Math.abs(y - py), Math.abs(x + w - px - pw), Math.abs(y + h - py - ph));

  // A picture says nothing about its parts, so only the page can.
  const at = (box) => {
    const [x, y] = [box[0] + box[2] / 2, box[1] + box[3] / 2];
    const over = given.filter((part) => meets(part.box, box));
    const size = (part) => part.box[2] * part.box[3];
    const holds = over.filter((part) => x >= part.box[0] && x <= part.box[0] + part.box[2] && y >= part.box[1] && y <= part.box[1] + part.box[3]);
    return (holds.length ? holds : over).sort((one, two) => size(one) - size(two))[0];
  };
  const found = [];
  if (wanted) {
    const free = new Set(given);
    const pairs = [];
    const lone = [];
    // The parts that agree in everything find each other first, then the nearest with the same
    // text, and boxes that cover each other.
    const taken = (part, fits) => {
      let best;
      for (const other of free) {
        if (other.kind !== part.kind || !fits(other)) continue;
        const far = apart(part.box, other.box);
        if (!best || far < best.far) best = { other, far };
      }
      if (best) {
        free.delete(best.other);
        pairs.push([part, best.other]);
      }
      return Boolean(best);
    };
    const cover = (one, two) => {
      const w = Math.min(one[0] + one[2], two[0] + two[2]) - Math.max(one[0], two[0]);
      const h = Math.min(one[1] + one[3], two[1] + two[3]) - Math.max(one[1], two[1]);
      const both = Math.max(0, w) * Math.max(0, h);
      return both / (one[2] * one[3] + two[2] * two[3] - both);
    };
    const equal = (one, two) => (one.text === two.text || one.kind === "image") && place(one.box, two.box) < 0.6 && Object.keys(one.css).every((name) => one.css[name] === two.css[name]);
    let open = wanted.filter((part) => !taken(part, (other) => equal(part, other)));
    pairs.length = 0;
    open = open.filter((part) => !(part.text && part.kind !== "image" && taken(part, (other) => other.text === part.text)));
    open = open.filter((part) => part.kind === "text" || !taken(part, (other) => cover(part.box, other.box) > 0.4));
    lone.push(...open.map((part) => ({ what: "gone", part })), ...[...free].map((part) => ({ what: "more", part })));
    for (const one of lone) if (guilty(one.part)) found.push({ ...one, box: one.part.box, place: one.what === "more" ? one.part.place : at(one.part.box)?.place });

    const shifts = new Map();
    for (const [part, other] of pairs) {
      // A box of another size moves what is in it, also if it shows no edge itself.
      const still = place(part.box, other.box) < 0.6;
      if (!(still ? guilty(part) || guilty(other) : inside(part.box) || inside(other.box))) continue;
      // The padding and the height of a line only move things.
      // A border without a width has a color too, and nobody sees it.
      const unseen = (name) => {
        const side = /^border-(top|bottom)-color$/.exec(name)?.[1];
        return side && [part, other].every((own) => own.css[`border-${side}-width`] === "0px");
      };
      const looks = Object.keys(part.css).filter((name) => part.css[name] !== other.css[name] && !unseen(name) && !(still && /^(padding|line-height)/.test(name))).map((name) => [name, part.css[name], other.css[name]]);
      const [x, y, w, h] = part.box.map((n, i) => Math.round((other.box[i] - n) * 10) / 10);
      if (looks.length) found.push({ what: "look", part, looks, box: other.box, place: other.place });
      else if (Math.abs(w) > 0.5 || Math.abs(h) > 0.5) found.push({ what: "size", part, box: other.box, from: part.box, place: other.place });
      else if (Math.abs(x) > 0.05 || Math.abs(y) > 0.05) {
        // One part that is too high moves all below it, so only the first of them is news.
        const key = `${Math.round(x)} ${Math.round(y)}`;
        const first = shifts.get(key);
        if (first) first.more++;
        else shifts.set(key, { what: "moved", part, box: other.box, by: [x, y], more: 0, place: other.place });
      }
    }
    for (const shift of shifts.values()) found.push(shift);
  }
  for (const region of regions) {
    if (found.some((one) => meets(wide(one.box), region.box))) continue;
    const part = at(region.box);
    found.push({ what: "pixels", part, box: region.box, pixels: region.pixels, most: region.most, place: part?.place });
  }
  const order = { gone: 0, more: 1, look: 2, size: 3, pixels: 4, moved: 5 };
  found.sort((one, two) => order[one.what] - order[two.what] || one.box[1] - two.box[1] || one.box[0] - two.box[0]);
  answer.found = found;
  return answer;
}
