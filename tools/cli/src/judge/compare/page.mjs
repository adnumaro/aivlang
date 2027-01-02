// What the comparison asks a page, in a world of its own beside the scripts of that page.
async (ask) => {
  const PLACE = "aiv-part:";
  // Whatever comes back has a limit, because a design may be made to have none.
  const short = (text, most = 200) => {
    const value = String(text ?? "");
    // Keep both halves of a UTF-16 pair together, or Chromium's reply cannot be read.
    return value.slice(0, value.codePointAt(most - 1) > 0xffff ? most - 1 : most);
  };
  const flat = (text) => short(short(text, 20000).replace(/\s+/g, " ").trim());
  const seen = (e) => e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  const box = (r) => [r.x + scrollX, r.y + scrollY, r.width, r.height].map((n) => Math.round(n * 10) / 10);

  // The judge's build writes the place of each part into its class. The stylesheet must not see it.
  const places = new WeakMap();
  // Later measurements share this isolated world. No source marker enters the page's CSS.
  globalThis.aivSource = (node) => {
    for (let e = node; e; e = e.parentElement) if (places.has(e)) return places.get(e);
  };
  for (const e of document.querySelectorAll(`[class*="${PLACE}"]`)) {
    const own = [...e.classList];
    const marker = own.find((name) => name.startsWith(PLACE));
    if (!marker) continue;
    const place = marker.slice(PLACE.length);
    places.set(e, place);
    if (ask.do !== "contrast") e.dataset.aivPlace = place;
    const rest = own.filter((name) => !name.startsWith(PLACE)).join(" ");
    if (rest) e.className.baseVal === undefined ? (e.className = rest) : e.setAttribute("class", rest);
    else e.removeAttribute("class");
  }

  // A browser leaves out a declaration that it does not understand, and says nothing. One for
  // another browser begins with the word of that browser.
  if (ask.do === "unknown") {
    const other = /^(.*:)?-(moz|ms|o)-/i;
    const names = (name, value) => {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(`@font-face { ${name}: ${value} }`);
      return sheet.cssRules[0]?.style.length > 0;
    };
    // What a browser does not know about the screen is neither true nor false for it.
    const sees = (query) => matchMedia(query).matches || matchMedia("not " + query).matches;
    const holds = (when) => {
      if (!when.startsWith("@media ")) return CSS.supports(`selector(a${when})`);
      let open = 0, from = 0;
      return [...when].every((letter, at) => {
        if (letter === "(" && !open++) from = at;
        return letter !== ")" || --open || sees([...when].slice(from, at + 1).join(""));
      });
    };
    return ask.own.flatMap(({style, name, value}, at) => other.test(name) || other.test(value)
      || (style === "When" ? holds(name) : style === "Face" ? names(name, value)
        : CSS.supports(name, value.replace(/\s*!\s*important$/i, ""))) ? [] : [at]);
  }

  // Follow transparent boxes to the first solid fill. Do not guess at composited colors
  // or whether a shadow or separate stroke makes the letters readable.
  if (ask.do === "contrast") {
    if (ask.toggle) {
      const box = document.querySelector("input[type=checkbox]:not([name])");
      box.click();
      if (!box.checked) throw Error("The local control did not change state.");
    }
    const links = document.querySelectorAll('link[rel="stylesheet"]');
    if (!document.querySelector("main") || [...links].some((e) => !e.sheet))
      throw Error("The page or a stylesheet did not load.");
    await document.fonts.ready;
    const opaque = (value) => {
      const rgb = /^rgb\((\d+), (\d+), (\d+)\)$/.exec(value);
      const match = rgb ?? /^color\(srgb (\S+) (\S+) (\S+)\)$/.exec(value);
      if (!match) return;
      const channels = match.slice(1).map((n) => Number(n) / (rgb ? 255 : 1));
      if (!channels.every((v) => v >= 0 && v <= 1)) return;
      // The Kit compares these names for equality. Never round a channel to fit a byte.
      const bytes = channels.map((v) => v * 255);
      const name = bytes.every(Number.isInteger)
        ? "#" + bytes.map((n) => n.toString(16).padStart(2, "0")).join("")
        : `color(srgb ${channels.join(" ")})`;
      // Relative luminance in sRGB, https://www.w3.org/TR/WCAG22/#dfn-relative-luminance
      const [r, g, b] = channels.map((v) =>
        v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
      return { name, light: 0.2126 * r + 0.7152 * g + 0.0722 * b };
    };
    const clear = (color) => /^(rgba\(.*, 0\)|color\(srgb .* \/ 0\))$/.test(color);
    const html = document.documentElement, root = getComputedStyle(html);
    // With no root paint the body usually supplies the canvas, even outside its box.
    const bodyCanvas = clear(root.backgroundColor) && root.backgroundImage === "none"
      && root.contain === "none" && getComputedStyle(document.body).contain === "none";
    const canvas = ["normal", "light", "only light"].includes(root.colorScheme)
      ? opaque("rgb(255, 255, 255)") : undefined;
    const inside = (e, texts, style) => {
      // The border can have a different color. A negative margin can place
      // text over it even when the text fits inside the outer rectangle.
      const left = parseFloat(style.borderLeftWidth), right = parseFloat(style.borderRightWidth);
      const top = parseFloat(style.borderTopWidth), bottom = parseFloat(style.borderBottomWidth);
      const boxes = [...e.getClientRects()];
      return texts.every((node) => {
        const range = document.createRange();
        range.selectNodeContents(node);
        const runs = [...range.getClientRects()];
        return runs.length && runs.every((r) => r.width > 0 && r.height > 0 &&
          boxes.some((box) => box.left + left <= r.left && r.right <= box.right - right
            && box.top + top <= r.top && r.bottom <= box.bottom - bottom));
      });
    };
    const background = (e, texts) => {
      let paper;
      for (let parent = e; parent; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        // Effects on the whole subtree matter even above an opaque background.
        if (style.opacity !== "1" || style.mixBlendMode !== "normal" || style.filter !== "none"
            || style.clipPath !== "none" || style.maskImage !== "none" || style.transform !== "none"
            || style.translate !== "none" || style.rotate !== "none" || style.scale !== "none"
            || style.perspective !== "none" || style.backdropFilter !== "none") return;
        if (paper) continue;
        if (style.backgroundImage !== "none" || style.boxShadow !== "none"
            || style.backgroundClip !== "border-box" || style.display === "contents"
            || ["::before", "::after"].some((part) => getComputedStyle(parent, part).content !== "none")) return;
        const transparent = clear(style.backgroundColor);
        const canvasFill = parent === html || (parent === document.body && bodyCanvas);
        const border = style.borderTopWidth !== "0px" || style.borderBottomWidth !== "0px"
          || style.borderLeftWidth !== "0px" || style.borderRightWidth !== "0px";
        if (parent !== e && (border || (!transparent && !canvasFill)) && !inside(parent, texts, style)) return;
        if (transparent) {
          if (["absolute", "fixed", "sticky"].includes(style.position)) return;
          continue;
        }
        paper = opaque(style.backgroundColor);
        if (!paper) return;
      }
      return paper ?? canvas;
    };
    const unsure = [], inks = [];
    let shadow = false;
    const measured = [];
    let skipped = 0;
    for (const e of document.querySelectorAll("body *")) {
      if (!(e instanceof HTMLElement) || !seen(e)) continue;
      // Whoever cannot press a control needs no contrast on it, https://www.w3.org/TR/WCAG22/#contrast-minimum
      if (e.closest(":disabled")) continue;
      const texts = [...e.childNodes].filter((n) => n.nodeType === 3 && n.data.trim());
      if (!texts.length) continue;
      if (measured.length + skipped >= 6000) throw Error("The page has more than 6000 text elements.");
      const css = getComputedStyle(e);
      const plain = (style) => style.color === css.color && style.webkitTextFillColor === css.color
        && style.webkitTextStrokeWidth === "0px" && style.textShadow === "none"
        && style.backgroundImage === "none" && style.boxShadow === "none";
      const special = (pseudo) => {
        const style = getComputedStyle(e, pseudo);
        return !plain(style) || !["rgba(0, 0, 0, 0)", css.backgroundColor].includes(style.backgroundColor);
      };
      const ink = opaque(css.color), paper = background(e, texts);
      if (!ink || !paper || !plain(css)
          || special("::first-letter") || special("::first-line") || !inside(e, texts, css)) {
        skipped++;
        const fill = css.webkitTextFillColor;
        const even = ["::first-letter", "::first-line"].every((part) => getComputedStyle(e, part).webkitTextFillColor === fill);
        const ranges = texts.map((node) => {
          const range = document.createRange();
          range.selectNodeContents(node);
          return range;
        });
        const rects = ranges.flatMap((range) => [...range.getClientRects()]).filter((r) => r.width > 0 && r.height > 0);
        if (even && rects.length && css.webkitTextStrokeWidth === "0px" && css.backgroundClip !== "text") {
          inks.push([ranges, fill]);
          shadow ||= css.textShadow !== "none";
          // A text behind a translucent part, such as the page behind a window, is not what somebody reads.
          const free = rects.every((r) => {
            const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
            return !top || top === e || e.contains(top) || top.contains(e);
          });
          unsure.push({rects: rects.map((r) => [r.x, r.y, r.width, r.height]), free, place: globalThis.aivSource(e), text: flat(texts[0].data)});
        }
        continue;
      }
      const ratio = (Math.max(ink.light, paper.light) + 0.05) / (Math.min(ink.light, paper.light) + 0.05);
      measured.push({color: ink.name, background: paper.name, ratio, place: globalThis.aivSource(e),
        text: ink.name === paper.name || ratio < ask.least ? flat(texts[0].data) : undefined});
    }
    globalThis.aivInks = inks;
    return {measured, skipped, unsure, shadow, height: Math.max(html.scrollHeight, document.body.scrollHeight)};
  }

  // Whether the page says anything for a dark theme, also about a part that nobody sees yet.
  if (ask.do === "dark") {
    const says = (text) => /prefers-color-scheme|light-dark\(|color-scheme\s*:[^;}"]*dark/i.test(text);
    const read = (sheet) => {
      try {
        return says(sheet.media.mediaText) || [...sheet.cssRules].some((rule) => says(rule.cssText) || (rule.styleSheet && read(rule.styleSheet)));
      } catch {
        // A sheet of another site, such as one with fonts. The Kit blocks it, so it has no rule here.
        return false;
      }
    };
    return [...document.styleSheets].some(read) || says(document.documentElement.outerHTML);
  }

  // The same page without its letters. The shadow of a text stays, because it is behind it.
  if (ask.do === "bare") {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync("*, *::before, *::after, *::marker, *::placeholder { -webkit-text-fill-color: transparent !important; text-decoration-color: transparent !important; text-emphasis-color: transparent !important }");
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    return;
  }

  if (ask.do === "plain") {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync("* { text-shadow: none !important }");
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    return;
  }

  // Then each text stands on a stroke of its own color, and after that its letters come back on it in
  // another one. A highlight is painted right behind the letters, over all that is behind them. So the
  // browser itself says what becomes of the color in a translucent part or under a filter, and where
  // somebody sees a letter, also if it had the color behind it.
  if (ask.do === "inked" || ask.do === "marked") {
    const context = new OffscreenCanvas(1, 1).getContext("2d");
    const marks = new Map();
    for (const [ranges, fill] of globalThis.aivInks) marks.set(fill, [...(marks.get(fill) ?? []), ...ranges]);
    const rules = [...marks].map(([fill, ranges], at) => {
      CSS.highlights.set(`aiv-${at}`, new Highlight(...ranges));
      context.clearRect(0, 0, 1, 1);
      context.fillStyle = fill;
      context.fillRect(0, 0, 1, 1);
      const [red, green, blue] = context.getImageData(0, 0, 1, 1).data;
      const letter = ask.do === "inked" ? "transparent" : green > 128 && red < 128 && blue < 128 ? "#f0f" : "#0f0";
      return `::highlight(aiv-${at}) { background-color: ${fill}; color: ${letter}; -webkit-text-fill-color: ${letter}; text-shadow: none }`;
    });
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(rules.join(" "));
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    return;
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
  const told = (e, at) => {
    const [x, y, w, h] = box(target(e).getBoundingClientRect());
    const href = e.getAttribute("href");
    // A field can have the name "method" or "action", so only the attributes of a form count.
    const form = e.form && { at: [...document.forms].indexOf(e.form), quiet: /^dialog$/i.test(e.form.getAttribute("method") ?? "") };
    // Aiv renders a whole number as text so the browser keeps a mistyped value.
    const numeric = e.matches("input") && e.type === "text" && (e.inputMode === "numeric" || /\\d|\[0-9\]/.test(e.pattern));
    const type = numeric ? "integer" : e.matches("input, button") ? e.type : "";
    return { at, words: words(e).slice(0, 8), kind: kind(e), x, y, w, h, href: href && short(href, 500), action: e.form?.getAttribute("action") ? short(e.form.getAttribute("action"), 500) : null, form, type, required: !!e.required, checked: !!e.checked, place: e.dataset.aivPlace };
  };

  if (ask.do === "controls") {
    const all = controls();
    if (all.length > 2000) throw Error("it has more than 2000 things to press");
    return all.map(told).filter((c) => c.w >= 1 && c.h >= 1);
  }

  if (ask.do === "address") return location.href;

  // Keep the original open and closed states on the first visit. A filter may
  // hide just the closed parts. On a second visit also try content inside them.
  if (ask.do === "toggled") {
    const box = document.querySelector("input[type=checkbox]:not([name])");
    const parts = document.querySelectorAll("details, [popover], dialog");
    for (const e of parts) {
      if (!ask.expand && !e.contains(box)) continue;
      e.removeAttribute("popover");
      e.removeAttribute("name");
      if (e.localName !== "div") e.setAttribute("open", "");
    }
    box.style.visibility = "";
    if (box.checked !== ask.on) box.click();
    // Somebody finds the box again if it, or a label of it, is drawn in the area of the page.
    const { scrollWidth, scrollHeight } = document.documentElement;
    const shows = [box, ...box.labels].some((e) => {
      const r = e.getBoundingClientRect();
      const [x, y] = [r.x + scrollX, r.y + scrollY];
      return e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && r.width > 0 && r.height > 0
        && x + r.width > 0 && y + r.height > 0 && x < scrollWidth && y < scrollHeight;
    });
    // The rules that wait for something this view does not have, such as paper, another width or
    // the mouse, each with the parts it is about now. The box itself is no part.
    const number = new Map([...document.querySelectorAll("*")].map((e, at) => [e, at]));
    const waits = [];
    const fits = (media) => !media?.mediaText || matchMedia(media.mediaText).matches;
    const read = (rules, waiting, outer) => {
      for (const rule of rules ?? []) {
        const own = waiting || rule instanceof CSSContainerRule || !fits(rule.media);
        if (rule instanceof CSSImportRule) read(rule.styleSheet?.cssRules, own, outer);
        let inner = outer;
        if (rule.selectorText) {
          inner = outer ? rule.selectorText.replaceAll("&", `:is(${outer})`) : rule.selectorText;
          const rest = inner.replace(/::[\w-]+(\([^()]*\))?|:(before|after|first-line|first-letter)\b/g, "");
          const calm = rest.replace(/:(hover|active|focus-visible|focus-within|focus|target)\b/g, "");
          let about = [];
          try {
            if (own || calm !== rest) about = [...document.querySelectorAll(calm)].filter((e) => e !== box);
          } catch {
            // Nothing is left of the selector, so it is about no part.
          }
          waits.push(about.map((e) => number.get(e)).join(" "));
        }
        read(rule.cssRules, own, inner);
      }
    };
    for (const sheet of document.styleSheets) read(sheet.cssRules, !fits(sheet.media));
    box.style.visibility = "hidden";
    return { shows, waits, parts: parts.length, place: box.closest("[data-aiv-place]")?.dataset.aivPlace };
  }

  // Does something with the control of this number. The Kit has chosen it from the list above, so
  // no word of the design comes in here. `click()` gives a page no more rights than it had, and a
  // press of the browser does.
  if (ask.do === "press" || ask.do === "type" || ask.do === "enter" || ask.do === "focus" || ask.do === "show") {
    const e = controls()[ask.at];
    if (!e) return null;
    const pressed = target(e);
    pressed.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
    const r = pressed.getClientRects()[0] ?? pressed.getBoundingClientRect();
    const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
    const top = document.elementFromPoint(x, y);
    if (!(top && (pressed.contains(top) || top.contains(pressed) || e.contains(top)))) return null;
    if (ask.do === "press") e.click();
    // Enter presses the first button that sends the form, also one that nobody sees.
    if (ask.do === "enter" && e.form) {
      const fields = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, "elements").get.call(e.form);
      const button = [...fields].find((own) => own.matches("button, input") && /^(submit|image)$/.test(own.type));
      if (button) button.click();
      else HTMLFormElement.prototype.requestSubmit.call(e.form);
    }
    if (ask.do === "focus") e.focus({ focusVisible: true, preventScroll: true });
    if (ask.do === "type") {
      e.focus({ preventScroll: true });
      const kind = e instanceof HTMLTextAreaElement ? HTMLTextAreaElement : HTMLInputElement;
      Object.getOwnPropertyDescriptor(kind.prototype, "value").set.call(e, ask.text);
      e.dispatchEvent(new InputEvent("input", { bubbles: true, data: ask.text, inputType: "insertText" }));
      e.dispatchEvent(new Event("change", { bubbles: true }));
    }
    return [x, y];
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

  // Ready for its picture: at the top, without a caret or a ring around what was pressed last.
  if (ask.do === "calm") {
    if (!ask.focus) document.activeElement?.blur?.();
    if (!ask.stay) scrollTo({ top: 0, left: 0, behavior: "instant" });
    await document.fonts.ready;
    const root = document.documentElement;
    return { height: Math.max(root.scrollHeight, document.body?.scrollHeight ?? 0), width: root.scrollWidth, scripts: document.scripts.length };
  }

  // The fonts that a page brings along, and those that did not come.
  if (ask.do === "fonts") {
    const faces = [];
    const read = (rules, base) => {
      for (const rule of rules) {
        if (rule instanceof CSSFontFaceRule) {
          const own = (name) => rule.style.getPropertyValue(name);
          const url = /url\(\s*["']?([^"')]+)/.exec(own("src"))?.[1];
          if (url && faces.length < 200) faces.push({ family: own("font-family").replace(/^["']|["']$/g, ""), weight: own("font-weight") || "400", style: own("font-style") || "normal", path: new URL(url, base).pathname });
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
    const failed = [...document.fonts].filter((face) => face.status === "error").map((face) => short(face.family.replace(/^["']|["']$/g, "")));
    return { faces, failed: failed.slice(0, 50) };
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
      if (parts.length > 6000) throw Error("it has more than 6000 parts");
      if (!seen(e)) continue;
      const css = getComputedStyle(e);
      const place = e.closest("[data-aiv-place]")?.dataset.aivPlace;
      const own = (kind, text, r, names) => {
        if (r.width < 0.5 || r.height < 0.5) return;
        parts.push({ kind, text, tag: e.tagName.toLowerCase(), place, box: box(r), css: Object.fromEntries(names.map((name) => [name, short(css.getPropertyValue(name))])) });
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
        own(field ? "field" : e.matches("img, video, canvas") ? "image" : "box", field ? flat(e.value || e.placeholder) : e.tagName === "IMG" ? flat(e.alt) : "", e.getBoundingClientRect(), field ? [...PAINT, ...LOOK] : e.tagName === "IMG" ? [] : PAINT);
    }
    // The ring around what the keyboard is on.
    const ringed = document.activeElement;
    if (ringed && ringed !== document.body) {
      const css = getComputedStyle(ringed);
      const names = css.outlineStyle === "none" ? ["outline-style"] : ["outline-style", "outline-width", "outline-color", "outline-offset"];
      const { x, y, width, height } = ringed.getBoundingClientRect();
      const exact = [x + scrollX, y + scrollY, width, height].map((n) => Math.round(n * 1000) / 1000);
      parts.push({ kind: "ring", text: "", tag: "", exact, place: ringed.closest("[data-aiv-place]")?.dataset.aivPlace, box: box(ringed.getBoundingClientRect()), css: Object.fromEntries(names.map((name) => [name, css.getPropertyValue(name)])) });
    }
    return parts;
  }
}
