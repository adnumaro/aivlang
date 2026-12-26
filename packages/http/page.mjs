// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

// Puts the page that a request brings back over the page on screen, and changes only what differs.
// It takes a link or a search form to the path of the open page, every form sent with POST, and a
// step back or forward between pages that it put there. Everything else stays with the browser.
// So does every answer that this file cannot use, and every browser that cannot wait with the address
// until the page is there (NavigationPrecommitController).

// A form answers for its fields: with a field named "attributes" or "matches", form.attributes and
// form.matches are that field. These always ask the browser's own definition.
const method = (owner, name) => Function.prototype.call.bind(owner.prototype[name]);
const getter = (owner, name) =>
    Function.prototype.call.bind(Object.getOwnPropertyDescriptor(owner.prototype, name).get);
const nodes = getter(Node, "childNodes"), after = getter(Node, "nextSibling");
const parent = getter(Node, "parentNode"), kind = getter(Node, "nodeName");
const remove = method(Node, "removeChild"), insert = method(Node, "insertBefore");
// moveBefore keeps focus, media, frames and open popovers. Safari does not have it yet.
const move = Element.prototype.moveBefore ? method(Element, "moveBefore") : insert;
const attributes = getter(Element, "attributes"), attribute = method(Element, "getAttribute");
const setAttribute = method(Element, "setAttributeNodeNS");
const dropAttribute = method(Element, "removeAttributeNode");
const within = method(Element, "querySelectorAll"), some = method(Element, "querySelector");
const equal = method(Node, "isEqualNode");
const matches = method(Element, "matches"), closest = method(Element, "closest");

const FIELDS = "input, select, textarea";
const STATE = `${FIELDS}, details, dialog`;
const HIDDEN = /^(hidden|submit|image)$/; // A value that the person does not see or change.
const PLACES = "dialog, section, article, nav, main, table, ul, ol";
const plain = Symbol("left to the browser");
const policy = window.trustedTypes?.createPolicy("aiv-page", { createHTML: text => text });

const sent = new Map(); // Field to what it held when its form was sent.
const opened = new WeakMap(); // Whether the server had each details and dialog open.
let path = location.pathname; // The page on screen. The address changes before it on a step back.
let answered = Promise.resolve(); // Settles when the server has answered every form.
let flying = null; // The last form sent, until its answer.
let kept = null; // The page that another one replaced, for one step back.
let asking = null; // The reload on its way, which any act of the person calls off.

// What a field holds, and what the page gave it.
const ticks = field => field.type === "checkbox" || field.type === "radio";
const values = options => JSON.stringify(options.map(option => option.value));
const holds = field =>
    field.options ? values([...field.selectedOptions]) : ticks(field) ? field.checked : field.value;
function given(field) {
    if (field.options) {
        const all = [...field.options], marked = all.filter(option => option.defaultSelected);
        if (field.multiple) return values(marked);
        if (marked.length || field.size > 1) return values(marked.slice(-1));
        return values(all.filter(option => !option.disabled).slice(0, 1));
    }
    if (ticks(field)) return field.defaultChecked;
    if (field.value === field.defaultValue || field instanceof HTMLTextAreaElement) return field.defaultValue;
    // The browser completes some defaults, such as the middle of a range. Ask it for a new field.
    const fresh = document.createElement("input");
    for (const { name, value } of field.attributes) if (!/^(type|style)$/.test(name)) fresh.setAttribute(name, value);
    fresh.type = field.type;
    return fresh.value;
}

// The name that says that two elements are the same one: the id, or for a form without one, where it
// goes and the nearest id around it. A name that a page has twice says nothing.
function named(node) {
    if (!(node instanceof Element)) return null;
    const id = attribute(node, "id");
    if (id) return `${kind(node)} ${id}`;
    if (!(node instanceof HTMLFormElement)) return null;
    const around = closest(node, "[id]");
    return ["FORM", attribute(node, "method"), attribute(node, "action"), around && attribute(around, "id")].join("\n");
}
function index(root) {
    const found = new Map();
    for (const node of root.querySelectorAll("[id], form")) {
        const name = named(node);
        found.set(name, found.has(name) ? null : node);
    }
    return found;
}
// Without a name, first the same tag with the same attributes, then the same tag. A field also needs
// its own name and type, so text never lands in another field.
const exact = node => node instanceof Element
    ? kind(node) + [...attributes(node)].map(({ name, value }) => `\n${name}=${value}`).join("")
    : kind(node) + node.data;
function alike(node) {
    if (!(node instanceof Element)) return kind(node);
    const type = attribute(node, "type");
    const value = type === "checkbox" || type === "radio" ? attribute(node, "value") : "";
    return [kind(node), type, attribute(node, "name"), attribute(node, "form"), value].join("\n");
}

function patch(page, same, form) {
    // What the person typed or chose and has not sent. It wins over the new page.
    const typed = new Map(), drafts = new Set();
    for (const field of document.querySelectorAll(FIELDS)) {
        const now = holds(field);
        if (now === (sent.has(field) ? sent.get(field) : given(field))) continue;
        typed.set(field, now);
        if (field.form && field.form !== form) drafts.add(field.form);
    }
    const was = index(document), used = new Set(), left = [];

    // Attributes that belong to the person, or to the text that the person has not sent. A form with
    // such text keeps its hidden values and its address: they say which version the person started from.
    function keeps(node, name) {
        if (name === "open") return node instanceof HTMLDetailsElement || node instanceof HTMLDialogElement;
        if (name === "tabindex") return node === document.activeElement;
        if (name === "action") return drafts.has(node);
        if (name === "selected") return typed.has(node.closest("select"));
        if (name === "checked") return typed.has(node);
        if (name === "formaction") return drafts.has(node.form);
        if (name !== "value") return false;
        return typed.has(node) || drafts.has(node.form) && HIDDEN.test(node.type);
    }
    function dress(live, next) {
        const wanted = new Set();
        for (const item of [...attributes(next)]) {
            wanted.add(item.name);
            if (attribute(live, item.name) !== item.value && !keeps(live, item.name))
                setAttribute(live, item.cloneNode());
        }
        for (const item of [...attributes(live)])
            if (!wanted.has(item.name) && !keeps(live, item.name)) dropAttribute(live, item);
    }
    // Pair the children, put them in order, and only then go into each pair, because a pair further
    // down can take an element with a name from anywhere. What is left goes at the very end.
    function children(live, next) {
        const news = [...nodes(next)], olds = [...nodes(live)], pairs = new Map(), here = new Set();
        const join = (want, old) => { pairs.set(want, old); used.add(old); here.add(old); };
        for (const want of news) {
            const old = was.get(named(want));
            if (old && !used.has(old)) join(want, old);
        }
        for (const sign of [exact, alike]) {
            const free = Map.groupBy(olds.filter(old => !named(old) && !used.has(old)), sign);
            for (const want of news) {
                const old = !named(want) && !pairs.has(want) && free.get(sign(want))?.shift();
                if (old) join(want, old);
            }
        }
        const deeper = [];
        let at = olds[0] ?? null;
        for (const want of news) {
            for (; at && !here.has(at); at = after(at)) left.push(at);
            const old = pairs.get(want);
            if (old) {
                if (old === at || at && old === after(at)) at = after(old);
                else move(live, old, at);
                deeper.push([old, want]);
            } else if (want instanceof Element && [...within(want, "[id], form")].some(node => was.get(named(node)))) {
                const empty = document.importNode(want, false);
                insert(live, empty, at);
                deeper.push([empty, want]);
            } else insert(live, want, at);
        }
        for (; at; at = after(at)) if (!here.has(at)) left.push(at);
        for (const [old, want] of deeper) both(old, want);
    }
    function both(live, next) {
        if (!(live instanceof Element)) {
            if (live.data !== next.data) live.data = next.data;
            return;
        }
        // Most of a page is the same, and then only what a person can change needs a look.
        if (equal(live, next) && !matches(live, STATE) && !some(live, STATE)) return;
        dress(live, next);
        if (!(live instanceof HTMLTextAreaElement && typed.has(live))) children(live, next);
        if (matches(live, FIELDS) && !HIDDEN.test(live.type) && (!typed.has(live) || live.type === "radio"))
            settle(live, next);
        const open = opened.get(live);
        if (open !== undefined && open !== next.open) {
            if (live.open && !next.open && live instanceof HTMLDialogElement) live.close();
            else live.open = next.open;
            opened.set(live, next.open);
        }
    }
    function settle(live, next) {
        if (live.options) [...live.options].forEach((option, at) => {
            if (option.selected !== next.options[at].selected) option.selected = next.options[at].selected;
        });
        else if (ticks(live)) live.checked = next.checked;
        else if (live.value !== next.value) live.value = next.value;
    }

    dress(document.documentElement, page.documentElement);
    children(document.head, page.head);
    if (same) both(document.body, page.body);
    else document.body.replaceWith(page.body);
    for (const node of left) if (!used.has(node)) remove(parent(node), node);
    // A choice comes back when the new page still offers it.
    for (const [field, value] of typed) {
        if (field.type === "radio" && value && field.isConnected) field.checked = true;
        if (!field.options) continue;
        const wanted = JSON.parse(value), all = [...field.options];
        if (wanted.every(item => all.some(option => option.value === item)))
            for (const option of all) option.selected = wanted.includes(option.value);
        else for (const option of all) option.selected = option.defaultSelected;
    }
}

function remember() {
    for (const node of document.querySelectorAll("details, dialog"))
        if (!opened.has(node)) opened.set(node, node.open);
}

const usable = node => node instanceof HTMLElement && node !== document.body && !(node instanceof HTMLFormElement) &&
    node.isConnected && node.ownerDocument === document && !node.matches(":disabled") &&
    !node.closest("[inert]") && node.checkVisibility({ visibilityProperty: true });
function focusOn(node, scroll) {
    node.focus({ preventScroll: !scroll });
    if (document.activeElement === node) return;
    node.setAttribute("tabindex", "-1");
    node.addEventListener("blur", () => node.removeAttribute("tabindex"), { once: true });
    node.focus({ preventScroll: !scroll });
}

// Shows an answer. `act` is what the person did, and nothing when the server asked for the change.
function show({ page, ok, same }, act) {
    const focused = document.activeElement, line = [];
    for (let node = focused; node; node = parent(node)) line.push(node);
    const { selectionStart: start = null, selectionEnd: end } = focused ?? {};
    const box = act?.source && closest(act.source, "dialog, [popover]");
    // A field that asks for focus gets it when it is new and the person has not gone elsewhere.
    const first = act && focused === act.focus && page.querySelector("[autofocus]");
    patch(page, same, act?.form);
    sent.clear();
    remember();
    // What the person did from a dialog or a menu is done, unless the answer still has it open.
    if (same && ok && box?.isConnected) {
        if (box.matches(":popover-open")) box.hidePopover();
        else if (box.open && box instanceof HTMLDialogElement && !opened.get(box)) box.close();
    }
    if (!same || focused !== document.body || usable(first)) {
        const places = same ? line.filter(node => node instanceof Element && matches(node, PLACES)) : [];
        const target = [first, focused, document.activeElement, ...places,
            document.querySelector("h1"), document.querySelector("main")].find(usable);
        if (target && target !== document.activeElement) focusOn(target, target === first);
        // A new value and a move both take the caret away.
        if (target === focused && start !== null && (focused.selectionStart !== start || focused.selectionEnd !== end))
            focused.setSelectionRange(start, end, focused.selectionDirection);
    }
    if (act) document.ariaNotify?.(document.title);
}

// Sends the request that the browser would send, and reads a whole page or throws.
async function ask(to, { form, data, body, headers, signal, cache }) {
    const before = answered;
    const reply = (async () => {
        await before; // So the page that comes back has the effect of every form sent before.
        return fetch(to, {
            method: data ? "POST" : "GET", body, cache, mode: "same-origin",
            signal: data ? undefined : signal, headers: { ...headers, Accept: "text/html" },
        });
    })();
    if (form) {
        // What the server did not take is still the person's.
        const back = () => { for (const field of sent.keys()) if (field.form === form) sent.delete(field); };
        const settled = reply.then(({ ok }) => { if (!ok) back(); }, back);
        if (data) answered = settled;
        await settled;
    }
    const response = await reply;
    const stop = Object.assign(Error("Not a page of this service"), { response });
    if (!/^text\/html *(; *charset="?utf-8"? *)?$/i.test(response.headers.get("Content-Type"))) throw stop;
    if (/^ *attachment/i.test(response.headers.get("Content-Disposition"))) throw stop;
    const text = await response.text();
    const page = new DOMParser().parseFromString(policy ? policy.createHTML(text) : text, "text/html");
    // With scripts on, the browser reads the inside of noscript as text.
    for (const node of page.querySelectorAll("noscript")) node.textContent = node.innerHTML;
    // Another version of this file, or none: the service changed, or this is not its page.
    if (![...page.scripts].some(script => script.src === import.meta.url)) throw stop;
    signal?.throwIfAborted();
    // New style sheets first, so that nobody sees the page without them.
    const have = new Set([...document.styleSheets].map(sheet => sheet.href));
    await Promise.all([...page.querySelectorAll("link[rel~=stylesheet]")].filter(link => !have.has(link.href))
        .map(link => new Promise(done => {
            const early = document.importNode(link);
            early.onload = early.onerror = done;
            document.head.append(early);
        })));
    signal?.throwIfAborted();
    const url = data && !response.redirected ? location.href : response.url + new URL(to).hash;
    return { page, url, response, ok: response.ok };
}
// The same page is the same path, or a refusal that shows the form again.
const isSame = ({ page, response, ok }, form) => ok
    ? new URL(response.url).pathname === path
    : !!form && !!index(page).get(named(form));

function onNavigate(event) {
    const { navigationType: type, sourceElement: source, formData: data, signal } = event;
    const to = event.destination.url, back = type === "traverse";
    if (!event.canIntercept || event.info === plain || event.hashChange || event.downloadRequest !== null) return;
    if (type === "reload" || event.destination.sameDocument !== back) return;
    if (!back && !data && new URL(to).pathname !== path) return;
    if (source && (attribute(source, "referrerpolicy") || /noreferrer/i.test(attribute(source, "rel")))) return;

    const form = source instanceof HTMLFormElement ? source : source?.form ?? null;
    let body, headers;
    if (data) {
        const encoding = (attribute(source ?? form, "formenctype") || attribute(form, "enctype") || "").toLowerCase();
        if (encoding === "text/plain") return;
        if (encoding === "multipart/form-data") body = data;
        else {
            const lines = text => text.replace(/\r\n?|\n/g, "\r\n");
            body = new URLSearchParams([...data].map(([name, value]) => [lines(name), lines(value.name ?? value)]));
            headers = { "Content-Type": "application/x-www-form-urlencoded" };
        }
    }
    if (form) for (const field of document.querySelectorAll(FIELDS)) if (field.form === form) sent.set(field, holds(field));
    let act = { form, source, focus: document.activeElement };
    const from = navigation.currentEntry.key;
    const request = { form, data, body, headers, signal };
    // Two requests for one address wait for each other in the cache of the browser.
    asking?.abort();
    const quiet = { focusReset: "manual", scroll: "manual" };
    let answer;

    if (back) return event.intercept({ ...quiet, async handler() {
        try {
            answer = await ask(to, request);
            if (kept?.key === navigation.currentEntry.key) {
                document.body.replaceWith(kept.body);
                kept.focus?.focus({ preventScroll: true });
                act.focus = document.activeElement;
                ({ path } = kept);
                kept = null;
            }
            answer.same = isSame(answer);
            show(answer, act);
            path = location.pathname;
            event.scroll();
        } catch (error) {
            if (!signal.aborted) location.reload();
        }
    } });

    const flight = data && (flying = { form, text: spell(data) });
    event.intercept({ ...quiet, async precommitHandler(commit) {
        try {
            answer = await ask(to, request).catch(error => {
                if (!data || error.response || signal.aborted) throw error;
                // The answer is lost, and the server may have done what the form asks. Never send it
                // again: show what the server has now, with the form as the person left it.
                act = { focus: act.focus };
                return ask(location.href, { signal });
            });
            answer.same = isSame(answer, form);
            const history = !answer.same ? "push" : answer.url === location.href ? "replace" : type;
            commit.redirect(answer.url, { history });
            if (!answer.same) kept = { key: from, path, body: document.body, focus: act.focus };
        } catch (error) {
            const { response } = error;
            if (signal.aborted || response?.status === 204 || response?.status === 205) throw error;
            // Without a network the browser shows its error page, which takes the place of a page with
            // the same address. One step more keeps this page, and the text in it, one step back.
            if (data && !response) history.pushState(null, "", location.href);
            navigation.navigate(!data ? to : response?.redirected ? response.url : location.href,
                { history: !data ? type : response ? "push" : "replace", info: plain });
            throw error;
        } finally {
            if (flying === flight) flying = null;
        }
    }, async handler() {
        try {
            show(answer, act);
            path = location.pathname;
            if (!answer.same || location.hash) event.scroll();
        } catch {
            location.reload();
        }
    } });
}

const spell = data => JSON.stringify([...data].map(([name, value]) => [name, value.name ?? value]));
// The second press of a button while the first is on its way.
function onSubmit(event) {
    const { target: form, submitter } = event;
    if (flying?.form === form && flying.text === spell(new FormData(form, submitter))) event.preventDefault();
}

// While an application is being written, its pages name a stream of events. Each event, and each
// connection after the first, says that the page may have changed.
async function refresh() {
    await navigation.transition?.finished.catch(() => {});
    asking?.abort();
    const { signal } = asking = new AbortController();
    try {
        const answer = await ask(location.href, { signal, cache: "no-cache" });
        answer.same = isSame(answer);
        if (answer.same) show(answer);
        else location.reload();
    } catch (error) {
        if (error.response) location.reload();
    }
}
function listen(address, before) {
    const stream = new EventSource(address);
    stream.onopen = () => {
        if (before) refresh();
        before = true;
    };
    stream.onmessage = refresh;
    // Firefox gives up when the server is away for a moment.
    stream.onerror = () => stream.readyState === EventSource.CLOSED && setTimeout(listen, 1000, address, true);
}

if (window.NavigationPrecommitController) {
    remember();
    navigation.addEventListener("navigate", onNavigate);
    addEventListener("submit", onSubmit, true);
    const stream = document.querySelector('link[rel="alternate"][type="text/event-stream"]');
    if (stream) listen(stream.href);
}
