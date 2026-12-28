// What the comparison asks a page, in a world of its own beside the scripts of that page.
async (ask) => {
  const PLACE = "aiv-part:";
  const flat = (text) => (text ?? "").replace(/\s+/g, " ").trim();
  const seen = (e) => e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  const box = (r) => [r.x + scrollX, r.y + scrollY, r.width, r.height].map((n) => Math.round(n * 10) / 10);

  // The judge's build writes the place of each part into its class. The stylesheet must not see it.
  for (const e of document.querySelectorAll(`[class*="${PLACE}"]`)) {
    const own = [...e.classList];
    e.dataset.aivPlace = own.find((name) => name.startsWith(PLACE)).slice(PLACE.length);
    const rest = own.filter((name) => !name.startsWith(PLACE)).join(" ");
    if (rest) e.className.baseVal === undefined ? (e.className = rest) : e.setAttribute("class", rest);
    else e.removeAttribute("class");
  }

  // Everything that a person can press, with the words on it and those that a screen reader says.
  const CONTROLS = "a[href], button, summary, input:not([type=hidden]), select, textarea, [role=button], [role=menuitem], [role=tab], [role=switch], [onclick]";
  const words = (e) => {
    const labels = [...(e.labels ?? [])].map((label) => flat(label.innerText));
    const named = (e.getAttribute("aria-labelledby") ?? "").split(" ").map((id) => flat(document.getElementById(id)?.innerText));
    const button = /^(submit|button|reset)$/.test(e.type) ? e.value : "";
    return [e.matches("input, select, textarea") ? "" : flat(e.innerText), flat(e.getAttribute("aria-label")), flat(named.join(" ")), ...labels, flat(button), flat(e.placeholder), flat(e.title)].filter(Boolean);
  };
  const free = (e) => !e.matches(":disabled") && !e.closest("[inert]");
  // Inside an open modal, the page behind it cannot be pressed.
  const modals = [...document.querySelectorAll("dialog:modal, [aria-modal=true]")].filter(seen);
  const modal = modals.at(-1);
  const controls = () => [...document.querySelectorAll(CONTROLS)].filter((e) => seen(e) && free(e) && (!modal || modal.contains(e)));
  const kind = (e) =>
    e.matches("a") ? "link" : e.matches("select") ? "select"
    : e.matches("textarea") || (e.matches("input") && !/^(checkbox|radio|submit|button|reset|range|color|file|image)$/.test(e.type)) ? "text"
    : e.matches("input[type=checkbox], input[type=radio]") ? "choice" : e.matches("input:not([type=submit], [type=button], [type=reset], [type=image])") ? "other" : "button";
  // A choice that is not drawn itself is pressed at its label.
  const target = (e) => {
    const r = e.getBoundingClientRect();
    return (r.width < 2 || r.height < 2) && e.labels?.[0] ? e.labels[0] : e;
  };
  const told = (e) => {
    const [x, y, w, h] = box(target(e).getBoundingClientRect());
    return { words: words(e), kind: kind(e), x, y, w, h, href: e.getAttribute("href"), place: e.dataset.aivPlace };
  };

  if (ask.do === "controls") return controls().map(told).filter((c) => c.w >= 1 && c.h >= 1);

  // The control with these words, or the one at this place, and where the mouse has to go.
  if (ask.do === "find") {
    const all = controls();
    const same = (a, b) => a.toLowerCase() === b.toLowerCase();
    const near = (e) => {
      const c = told(e);
      return Math.hypot(c.x + c.w / 2 - ask.x, c.y + c.h / 2 - ask.y);
    };
    let found = all.filter((e) => words(e).some((own) => ask.words.some((word) => same(own, word))));
    if (ask.x !== undefined) {
      found.sort((a, b) => near(a) - near(b));
      if (!found.length) {
        const holds = (e) => {
          const c = told(e);
          return ask.x >= c.x && ask.x <= c.x + c.w && ask.y >= c.y && ask.y <= c.y + c.h;
        };
        found = all.filter(holds).sort((a, b) => near(a) - near(b));
      }
    }
    const [e] = found;
    if (!e) return null;
    const pressed = target(e);
    pressed.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const r = pressed.getClientRects()[0] ?? pressed.getBoundingClientRect();
    const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
    const top = document.elementFromPoint(x, y);
    if (ask.focus) e.focus({ focusVisible: true, preventScroll: true });
    const covered = !(top && (pressed.contains(top) || top.contains(pressed) || e.contains(top)));
    return { ...told(e), at: [x, y], covered };
  }

  // An artboard is there once its runtime has put something in place of the source.
  if (ask.do === "drawn") {
    const root = document.querySelector("#dc-root .sc-host");
    return Boolean(root?.firstElementChild) && !document.querySelector(".sc-placeholder");
  }

  // One sentence, also if the tool has put each value of it into an element of its own. Letters at
  // such a seam stand a part of a pixel elsewhere, which no author means. Nothing is pressed after
  // this.
  if (ask.do === "join") {
    for (const e of document.querySelectorAll(".sc-interp")) if (!e.children.length) e.replaceWith(...e.childNodes);
    document.body.normalize();
    return true;
  }

  // Brings a place of the page into the window and says where it is there.
  if (ask.do === "place") {
    scrollTo({ top: Math.max(0, ask.y - innerHeight / 2), left: 0, behavior: "instant" });
    return [ask.x - scrollX, ask.y - scrollY];
  }

  // Ready for its picture: at the top, without a caret or a ring around what was pressed last.
  if (ask.do === "calm") {
    if (!ask.focus) document.activeElement?.blur?.();
    if (!ask.stay) scrollTo({ top: 0, left: 0, behavior: "instant" });
    await document.fonts.ready;
    const root = document.documentElement;
    return { height: Math.max(root.scrollHeight, document.body?.scrollHeight ?? 0), width: root.scrollWidth, at: location.href };
  }

  // The fonts that a page brings along, and those that did not come.
  if (ask.do === "fonts") {
    const faces = [];
    const read = (rules, base) => {
      for (const rule of rules) {
        if (rule instanceof CSSFontFaceRule) {
          const own = (name) => rule.style.getPropertyValue(name);
          const url = /url\(\s*["']?([^"')]+)/.exec(own("src"))?.[1];
          if (url) faces.push({ family: own("font-family").replace(/^["']|["']$/g, ""), weight: own("font-weight") || "400", style: own("font-style") || "normal", path: new URL(url, base).pathname });
        } else if (rule instanceof CSSImportRule) sheet(rule.styleSheet);
        else if (rule.cssRules) read(rule.cssRules, base);
      }
    };
    const sheet = (own) => {
      try {
        if (own) read(own.cssRules, own.href ?? location.href);
      } catch {
        // A stylesheet of another site, which did not come anyway.
      }
    };
    for (const own of document.styleSheets) sheet(own);
    await document.fonts.ready;
    const failed = [...document.fonts].filter((face) => face.status === "error").map((face) => face.family.replace(/^["']|["']$/g, ""));
    return { faces, failed };
  }
  if (ask.do === "lend") {
    for (const face of ask.faces) document.fonts.add(new FontFace(face.family, `url(${JSON.stringify(face.url)})`, { weight: face.weight, style: face.style }));
    await Promise.allSettled([...document.fonts].map((face) => face.load()));
    return [...document.fonts].filter((face) => face.status === "error").map((face) => face.family);
  }

  // Every part that somebody sees, as the browser has put it.
  if (ask.do === "parts") {
    const LOOK = ["color", "font-family", "font-size", "font-weight", "font-style", "letter-spacing", "line-height", "text-decoration-line", "text-transform"];
    const PAINT = ["background-color", "background-image", "border-top-color", "border-top-width", "border-top-style", "border-right-width", "border-bottom-width", "border-bottom-color", "border-left-width", "border-radius", "box-shadow", "padding-top", "padding-right", "padding-bottom", "padding-left"];
    const parts = [];
    for (const e of document.querySelectorAll("body *")) {
      if (parts.length > 6000 || !seen(e)) continue;
      const css = getComputedStyle(e);
      const place = e.closest("[data-aiv-place]")?.dataset.aivPlace;
      const own = (kind, text, r, names) => {
        if (r.width < 0.5 || r.height < 0.5) return;
        parts.push({ kind, text, tag: e.tagName.toLowerCase(), place, box: box(r), css: Object.fromEntries(names.map((name) => [name, css.getPropertyValue(name)])) });
      };
      const texts = [...e.childNodes].filter((node) => node.nodeType === 3 && node.data.trim());
      if (texts.length) {
        const range = document.createRange();
        range.setStart(texts[0], 0);
        range.setEnd(texts.at(-1), texts.at(-1).length);
        own("text", flat(texts.map((node) => node.data).join("")), range.getBoundingClientRect(), LOOK);
      }
      // A drawing in the page and one in a file look the same, so each is one image.
      if (e instanceof SVGElement) {
        if (e.matches("svg") && !e.parentElement?.closest("svg")) own("image", flat(e.getAttribute("aria-label")), e.getBoundingClientRect(), []);
        continue;
      }
      const clear = /^(rgba\(.*, 0\)|transparent)$/;
      const bordered = ["top", "right", "bottom", "left"].some((side) => css.getPropertyValue(`border-${side}-style`) !== "none" && parseFloat(css.getPropertyValue(`border-${side}-width`)) > 0 && !clear.test(css.getPropertyValue(`border-${side}-color`)));
      const field = e.matches("input, select, textarea, progress");
      if (field || e.matches("img, video, canvas") || bordered || !clear.test(css.backgroundColor) || css.backgroundImage !== "none" || css.boxShadow !== "none")
        own(field ? "field" : e.matches("img, video, canvas") ? "image" : "box", field ? flat(e.value || e.placeholder) : e.tagName === "IMG" ? e.alt : "", e.getBoundingClientRect(), field ? [...PAINT, ...LOOK] : e.tagName === "IMG" ? [] : PAINT);
    }
    // The ring around what the keyboard is on.
    const ringed = document.activeElement;
    if (ringed && ringed !== document.body) {
      const css = getComputedStyle(ringed);
      const names = css.outlineStyle === "none" ? ["outline-style"] : ["outline-style", "outline-width", "outline-color", "outline-offset"];
      parts.push({ kind: "ring", text: "", tag: "", place: ringed.closest("[data-aiv-place]")?.dataset.aivPlace, box: box(ringed.getBoundingClientRect()), css: Object.fromEntries(names.map((name) => [name, css.getPropertyValue(name)])) });
    }
    return parts;
  }
}
