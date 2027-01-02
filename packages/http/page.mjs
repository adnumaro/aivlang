// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

// Puts the page that a request brings back over the page on screen, and changes only what differs.
// It takes a link or a search form to the path of the open page, every form sent with POST, and a
// step back or forward between pages that it put there. Everything else stays with the browser.
// So does every answer that this file cannot use, except an unconfirmed write, and every browser that
// cannot wait with the address until the page is there (NavigationPrecommitController).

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
const mark = method(Element, "setAttribute"), unmark = method(Element, "removeAttribute");
const within = method(Element, "querySelectorAll"), some = method(Element, "querySelector");
const equal = method(Node, "isEqualNode"), markup = getter(Element, "outerHTML");
const matches = method(Element, "matches"), closest = method(Element, "closest");

const FIELDS = "input, select, textarea";
const STATE = `${FIELDS}, details, dialog`;
const HIDDEN = /^(hidden|submit|image)$/; // A value that the person does not see or change.
const LEADS = ["href", "src", "formaction", "for", "popovertarget", "commandfor"];
const TRAITS = "[id], form, main, [name], a[href], area[href], audio[src], video[src], iframe[src], " +
    "[formaction], [for], [popovertarget], [commandfor]";
const ROWS = /^(LI|TR|DT|DD|FORM)$/; // One of many, even when there is only one.
const PLACES = "dialog, section, article, nav, main, table, ul, ol";
const plain = Symbol("left to the browser");
const policy = window.trustedTypes?.createPolicy("aiv-page", { createHTML: text => text });

const sent = new Map(); // Field to what it held when its form was sent.
const opened = new WeakMap(); // Whether the server had each details and dialog open.
let path = location.pathname; // The page on screen. The address changes before it on a step back.
let answered = Promise.resolve(); // Settles when the server has answered every form.
let flying = null; // The last form sent, until its answer.
let kept = null; // The page that another one replaced, for one step back.
// A form that the browser keeps for itself says that nothing of it stays. The markup says so to the
// browser, which still holds a whole page in its memory, as this file does.
const forget = root => {
    for (const form of within(root, "form[method=dialog]")) HTMLFormElement.prototype.reset.call(form);
};
let acted = false; // After a form, no page comes from the cache of the browser.
let asking = null; // The reload on its way. An act of the person and the answer to a form call it off.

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

// Which element is which. Text, focus and what is open go with an element, so a wrong pair would hand
// them to a neighbour. An element that nothing identifies is replaced, and its state goes with it.

// The id of a menu or a dialog that the Kit made ends in a number of its texts, and they can change
// while it is open. Without the number it says what the list does. `single` are those that both pages
// have once. Two lists that do the same have only the number to tell them apart, and it counts.
let single = new Set();
const bare = id => id.replace(/^((?:popover|dialog):.*;)\d+$/s, "$1");
const called = id => single.has(bare(id)) ? bare(id) : id;
function once(root) {
    const boxes = [...root.querySelectorAll("dialog[id], [popover][id]")];
    const all = Map.groupBy(boxes, node => bare(attribute(node, "id")));
    return new Set([...all.keys()].filter(id => all.get(id).length === 1));
}
// The name of one element in the whole page: its id, or for a form without one, where it goes and the
// nearest id around it. A page has one main. A name that a page has twice says nothing.
function named(node) {
    if (!(node instanceof Element)) return null;
    const id = attribute(node, "id");
    if (id) return `${kind(node)} ${called(id)}`;
    if (kind(node) === "MAIN") return "MAIN";
    if (!(node instanceof HTMLFormElement)) return null;
    const around = closest(node, "[id]");
    return ["FORM", attribute(node, "method"), attribute(node, "action"), around && called(attribute(around, "id"))].join("\n");
}
function index(root) {
    const found = new Map();
    for (const node of root.querySelectorAll("[id], form, main")) {
        const name = named(node);
        found.set(name, found.has(name) ? null : node);
    }
    return found;
}
function compare(page) {
    const theirs = once(page);
    single = new Set([...once(document)].filter(id => theirs.has(id)));
    return [index(document), index(page)];
}
// What identifies an element from the inside: `names` of the elements in it, and `leads`, which is
// where its links go and which fields it has. The value of a field says something only about a choice
// itself: a hidden version can become the one of the neighbour. `loose` are the leads that never show
// that two elements are different: a link to a state of this page, a value and a role.
function traits(node, index) {
    const names = new Set(), leads = new Set(), loose = new Set();
    // shortcut: the first hundred are enough to tell two long lists apart, and a page has few of these.
    const parts = node instanceof Element ? [node, ...[...within(node, TRAITS)].slice(0, 100)] : [];
    for (const part of parts) {
        const name = named(part);
        if (name && index.get(name) === part) names.add(name);
        for (const key of LEADS) {
            const own = attribute(part, key);
            if (own === null) continue;
            const to = called(own);
            leads.add(`${key} ${to}`);
            if (/^([?#]|$)/.test(to) || to.split(/[?#]/)[0] === path) loose.add(`${key} ${to}`);
        }
        if (attribute(part, "name")) leads.add(`name ${attribute(part, "name")} ${attribute(part, "type")}`);
    }
    if (node instanceof Element) for (const key of ["role", "value"]) {
        const own = key === "role" || node.type === "submit" || ticks(node) ? attribute(node, key) : null;
        if (own !== null) leads.add(`${key} ${own}`), loose.add(`${key} ${own}`);
    }
    return { names, leads, loose };
}
// The markup without what a person or this file can change in it.
const content = node => node instanceof Element
    ? markup(node).replace(/ (open|tabindex)="(-1)?"/g, "")
    : kind(node) + node.data;
const sort = node => node instanceof Element ? `${kind(node)} ${attribute(node, "type")}` : kind(node);

function patch(page, same, form) {
    // What the person typed or chose and has not sent. It wins over the new page.
    const typed = new Map(), drafts = new Set();
    for (const field of document.querySelectorAll(FIELDS)) {
        const value = holds(field);
        if (value === (sent.has(field) ? sent.get(field) : given(field))) continue;
        typed.set(field, value);
        if (field.form && field.form !== form) drafts.add(field.form);
    }
    const [was, now] = compare(page), used = new Set(), left = [], settled = [];

    // Attributes that belong to the person, or to the text that the person has not sent. A form with
    // such text keeps its hidden values and its address: they say which version the person started from.
    function keeps(node, name) {
        if (name === "open") return node instanceof HTMLDetailsElement || node instanceof HTMLDialogElement;
        // A page with a refused form has no such attribute, and without it this one would close.
        if (name === "popover") return matches(node, ":popover-open");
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
    // Pairs the children of two elements that are the same one.
    function pair(olds, news) {
        const pairs = new Map();
        const join = (want, old) => { pairs.set(want, old); used.add(old); };
        const free = () => [olds.filter(old => !used.has(old)), news.filter(want => !pairs.has(want))];
        // 1. The same name, wherever it was.
        for (const want of news) {
            const name = named(want), old = name && now.get(name) === want && was.get(name);
            if (old && !used.has(old)) join(want, old);
        }
        let [before, next] = free();
        if (!before.length || !next.length) return pairs;
        // 2. The cells of a row, by their column.
        if (olds.length === news.length && before.every(old => /^T[DH]$/.test(kind(old)))) {
            news.forEach((want, at) => { if (!pairs.has(want) && kind(want) === kind(olds[at])) join(want, olds[at]); });
            return pairs;
        }
        const known = new Map();
        const about = (node, index) => known.get(node) ?? known.set(node, traits(node, index)).get(node);
        // Two elements are different when they share no more than half of what identifies them. Names
        // count before links, because a link can lead to something that the element only mentions. What
        // two brothers have identifies none of them, so `first` and `second` say what counts.
        const differ = (old, want, first = () => true, second = first) => {
            const [a, b] = [about(old, was), about(want, now)], level = a.names.size && b.names.size ? "names" : "leads";
            const mine = [...a[level]].filter(sign => first(level, sign) && !a.loose.has(sign));
            const theirs = new Set([...b[level]].filter(sign => second(level, sign) && !b.loose.has(sign)));
            const shared = mine.filter(sign => theirs.has(sign)).length;
            return mine.length > 0 && theirs.size > 0 && shared * 2 <= Math.min(mine.length, theirs.size);
        };
        // 3. The only one of its kind, such as the one list of a section.
        const older = Map.groupBy(olds, sort), newer = Map.groupBy(news, sort);
        for (const [key, [want, ...more]] of newer) {
            const [old, ...others] = older.get(key) ?? [];
            if (!old || more.length || others.length || pairs.has(want) || used.has(old) || ROWS.test(kind(want))) continue;
            if (!differ(old, want)) join(want, old);
        }
        [before, next] = free();
        if (!before.length || !next.length) return pairs;
        // 4. The same content, so that nobody shifts when one goes or comes. When it is there several
        // times, only the same number of times says which is which. A form that nothing names has to be
        // in its old place as well, because all that tells it from the next can be a version.
        const had = Map.groupBy(before, content);
        for (const [text, wants] of Map.groupBy(next, content)) {
            const same = had.get(text);
            if (same?.length === wants.length) wants.forEach((want, at) => {
                if (!vague(want) || news.indexOf(want) === olds.indexOf(same[at])) join(want, same[at]);
            });
        }
        [before, next] = free();
        if (!before.length || !next.length) return pairs;
        // 5. What identifies them from the inside.
        const alone = (nodes, index, level) => {
            const found = new Map();
            for (const node of nodes) for (const sign of about(node, index)[level])
                found.set(sign, found.has(sign) ? null : node);
            return found;
        };
        const mine = { names: alone(olds, was, "names"), leads: alone(olds, was, "leads") };
        const theirs = { names: alone(news, now, "names"), leads: alone(news, now, "leads") };
        for (const level of ["names", "leads"]) {
            const votes = new Map(), best = new Map();
            for (const [sign, want] of theirs[level]) {
                const old = mine[level].get(sign);
                if (!want || !old || used.has(old) || pairs.has(want) || sort(old) !== sort(want)) continue;
                const mark = votes.get(want) ?? votes.set(want, new Map()).get(want);
                mark.set(old, (mark.get(old) ?? 0) + 1);
            }
            const rate = (node, other, count) => {
                const top = best.get(node);
                if (!top || count > top.count) best.set(node, { count, other });
                else if (count === top.count) top.other = null;
            };
            for (const [want, marks] of votes)
                for (const [old, count] of marks) rate(want, old, count), rate(old, want, count);
            for (const want of votes.keys()) {
                const old = best.get(want).other;
                if (!old || best.get(old).other !== want || kind(want) === "FORM") continue;
                if (!differ(old, want, (level, sign) => mine[level].get(sign), (level, sign) => theirs[level].get(sign)))
                    join(want, old);
            }
        }
        return pairs;
    }
    const vague = node => node instanceof Element && [node, ...within(node, "form")]
        .some(form => form instanceof HTMLFormElement && now.get(named(form)) !== form);
    // Put the children in order, and only then go into each pair, because a pair further down can take
    // an element with a name from anywhere. What is left goes at the very end.
    function children(live, next) {
        const news = [...nodes(next)], olds = [...nodes(live)];
        const pairs = pair(olds, news), here = new Set(pairs.values());
        const deeper = [];
        let at = olds[0] ?? null;
        for (const want of news) {
            for (; at && !here.has(at); at = after(at)) left.push(at);
            const old = pairs.get(want);
            if (old) {
                if (old === at || at && old === after(at)) at = after(old);
                else move(live, old, at);
                deeper.push([old, want]);
            } else if (want instanceof Element && [...within(want, "[id], form, main")].some(node => was.get(named(node)))) {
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
        const field = matches(live, FIELDS) && !HIDDEN.test(live.type) && (!typed.has(live) || live.type === "radio");
        // Before the children of the new page leave it.
        const value = field && (next.options ? [...next.options].map(option => option.selected) : next.value);
        dress(live, next);
        if (!(live instanceof HTMLTextAreaElement && typed.has(live))) children(live, next);
        if (field) settled.push([live, value, next.checked]);
        const open = opened.get(live);
        if (open !== undefined && open !== next.open) {
            if (live.open && !next.open && live instanceof HTMLDialogElement) live.close();
            else live.open = next.open;
            opened.set(live, next.open);
        }
    }
    function settle(live, value, checked) {
        if (live.options) [...live.options].forEach((option, at) => {
            if (option.selected !== value[at]) option.selected = value[at];
        });
        else if (ticks(live)) live.checked = checked;
        else if (live.value !== value) live.value = value;
    }

    dress(document.documentElement, page.documentElement);
    children(document.head, page.head);
    if (same) both(document.body, page.body);
    else document.body.replaceWith(page.body);
    for (const node of left) if (!used.has(node)) remove(parent(node), node);
    for (const [field, value, checked] of settled) settle(field, value, checked);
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
    const boxes = []; // From the inside out, because a dialog can stand in a menu.
    for (let node = act?.source; (node = node && closest(node, "dialog, [popover]")); node = parent(node))
        boxes.push(node);
    patch(page, same, act?.form);
    // As in a browser without this script, what the page marks for the focus gets it, also in an
    // element that was there before. Not if the person has gone elsewhere since.
    const first = act && focused === act.focus && document.querySelector("[autofocus]");
    sent.clear();
    remember();
    // The person may have closed a section since the last reply. Show the new answer even if
    // the server marked the same section open both times. Leave unrelated sections alone.
    if (first) for (let node = parent(first); node instanceof Element; node = parent(node)) {
        if (opened.get(node) && !node.open) node.open = true;
    }
    // What the person did from a dialog or a menu is done, unless the answer still has it open.
    if (same && ok) for (const box of boxes) {
        if (first && box.contains(first)) continue;
        if (box.matches(":popover-open")) box.hidePopover();
        else if (box.open && box instanceof HTMLDialogElement && !opened.get(box)) box.close();
    }
    if (!same || focused !== document.body || usable(first)) {
        const places = same ? line.filter(node => node instanceof Element && matches(node, PLACES)) : [];
        const target = [first, focused, document.activeElement, ...places,
            document.querySelector("main"), document.querySelector("h1"), ...document.body.children].find(usable);
        if (target && target !== document.activeElement) focusOn(target, target === first);
        // A new value and a move both take the caret away.
        if (target === focused && start !== null && (focused.selectionStart !== start || focused.selectionEnd !== end))
            focused.setSelectionRange(start, end, focused.selectionDirection);
    }
    // A field that has the focus already is not read out again, and it can have new words.
    const about = first && first === focused && attribute(first, "aria-describedby")?.split(" ") || [];
    const words = about.map(id => document.getElementById(id)?.textContent).join(" ");
    if (act) document.ariaNotify?.(words || document.title);
}

// Sends the request that the browser would send, and reads a whole page or throws.
async function ask(to, { form, data, body, headers, signal, cache }) {
    const before = answered;
    // As the browser does for a form and for the page after it. What it kept from before is old.
    acted ||= !!data;
    const reply = (async () => {
        await before; // So the page that comes back has the effect of every form sent before.
        return fetch(to, {
            method: data ? "POST" : "GET", body, mode: "same-origin", cache: acted ? "no-cache" : cache,
            signal: data ? undefined : signal, headers: { ...headers, Accept: "text/html" },
        });
    })();
    if (form) {
        // What the server did not take is still the person's. A password is not once there is an
        // answer: no page gives one back, and nobody sees that the next one goes behind it.
        const back = answer => {
            for (const field of sent.keys())
                if (field.form === form && !(answer && field.type === "password")) sent.delete(field);
        };
        const settled = reply.then(answer => { if (!answer.ok) back(answer); }, () => back());
        if (data) answered = settled;
        await settled;
    }
    const response = await reply;
    const stop = Object.assign(Error("Not a page of this service"), { response });
    // Even a readable failure page can offer a new Once. Only the original form can retry this write.
    if (unconfirmed(data, response)) throw stop;
    if (!/^text\/html *(; *charset="?utf-8"? *)?$/i.test(response.headers.get("Content-Type"))) throw stop;
    if (/^ *attachment/i.test(response.headers.get("Content-Disposition"))) throw stop;
    const text = await response.text();
    const page = new DOMParser().parseFromString(policy ? policy.createHTML(text) : text, "text/html");
    // With scripts on, the browser reads the inside of noscript as text.
    for (const node of page.querySelectorAll("noscript")) node.textContent = node.innerHTML;
    // Another version of this file, or none: the service changed, or this is not its page.
    if (![...page.scripts].some(script => script.src === import.meta.url)) throw stop;
    signal?.throwIfAborted();
    // Updating the DOM cannot replace the response's policy. Navigate to a
    // fresh document before loading resources under a different policy.
    const resources = doc => doc.querySelector('meta[http-equiv="Content-Security-Policy"]')?.content;
    if (resources(page) !== resources(document)) throw stop;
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
    : !!form && !!compare(page)[1].get(named(form));

// A redirect confirms an act even when the page after it fails. A separate GET cannot confirm it.
const unconfirmed = (data, response) => data?.has("Once") && (!response || !response.redirected && response.status >= 500);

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
    if (flight && form) mark(form, "aria-busy", "true");
    let lost = false;
    event.intercept({ ...quiet, async precommitHandler(commit) {
        try {
            answer = await ask(to, request).catch(error => {
                if (!data || data.has("Once") || error.response || signal.aborted) throw error;
                // The answer is lost, and the server may have done what the form asks. Never send it
                // again: show what the server has now, with the form as the person left it.
                act = { focus: act.focus };
                lost = true;
                return ask(location.href, { signal });
            });
            answer.same = isSame(answer, form);
            const history = !answer.same ? "push" : answer.url === location.href ? "replace" : type;
            commit.redirect(answer.url, { history });
            if (!answer.same) {
                forget(document.body);
                kept = { key: from, path, body: document.body, focus: act.focus };
            }
        } catch (error) {
            const { response } = error;
            if (signal.aborted || response?.status === 204 || response?.status === 205) throw error;
            if (unconfirmed(data, response)) {
                unsure(form, "We do not know whether that was saved. Check before sending it again.");
                throw error;
            }
            if (data && !response && unsure(form)) throw error;
            // Without a network the browser shows its error page, which takes the place of a page with
            // the same address. One step more keeps this page, and the text in it, one step back.
            if (data && !response) history.pushState(null, "", location.href);
            navigation.navigate(!data ? to : response?.redirected ? response.url : location.href,
                { history: !data ? type : response ? "push" : "replace", info: plain });
            throw error;
        } finally {
            if (flying === flight) flying = null;
            if (flight && form) unmark(form, "aria-busy");
        }
    }, async handler() {
        try {
            // No other answer has the words of this one, and a reload that waits would ask for one.
            if (data) asking?.abort();
            show(answer, act);
            path = location.pathname;
            if (lost) unsure(form);
            else if (!answer.same || location.hash) event.scroll();
        } catch {
            location.reload();
        }
    } });
}

// Nobody knows whether the form did something. The head of a page with an act has
// the words for that. They go to the start of the form, or of the page if the form is not there any
// more, and the next page takes them away.
let unsaid = null;
function unsure(form, fallback) {
    const text = document.querySelector("meta[name=aiv-unknown]")?.content || fallback;
    if (!text) return false;
    const place = form && document.contains(form) ? form : document.querySelector("main") ?? document.body;
    unsaid?.remove();
    unsaid = document.createElement("p");
    mark(unsaid, "role", "alert");
    unsaid.textContent = text;
    insert(place, unsaid, nodes(place)[0] ?? null);
    focusOn(unsaid, true);
    return true;
}

const spell = data => JSON.stringify([...data].map(([name, value]) => [name, value.name ?? value]));
// The second press of a button while the first is on its way.
function onSubmit(event) {
    const { target: form, submitter } = event;
    if (flying?.form === form && flying.text === spell(new FormData(form, submitter))) event.preventDefault();
}

// While an application is being written, its pages name a stream of events. Each event, and each
// connection after the first, says that the page may have changed. So does a page that comes out of
// the memory of the browser.
async function refresh(development = false) {
    asking?.abort();
    const { signal } = asking = new AbortController();
    await window.navigation?.transition?.finished.catch(() => {});
    // A rebuild can wait for the person to resolve an uncertain write. A history
    // restore still has to recheck the session, even on a development server.
    if (development && unsaid?.isConnected) return;
    try {
        const answer = await ask(location.href, { signal, cache: "no-cache" });
        answer.same = isSame(answer);
        if (answer.same) show(answer);
        else location.reload();
    } catch (error) {
        if (error.response) location.reload();
    }
}
function listen(address) {
    let stream = null, before = document.hidden;
    const rebuild = () => refresh(true);
    const open = () => {
        // A browser has six connections for one site, and each tab would take one of them.
        if (document.hidden) return stream?.close();
        if (stream && stream.readyState !== EventSource.CLOSED) return;
        stream = new EventSource(address);
        stream.onopen = () => {
            if (before) rebuild();
            before = true;
        };
        stream.onmessage = rebuild;
        // Firefox gives up when the server is away for a moment.
        stream.onerror = () => stream.readyState === EventSource.CLOSED && setTimeout(open, 1000);
    };
    document.addEventListener("visibilitychange", open);
    open();
}

// A browser takes a page out of its memory without a question, also after the person has signed out or
// somebody else has signed in. This holds for the browsers without the interface below too.
addEventListener("pagehide", () => forget(document.body));
addEventListener("pageshow", event => {
    if (!event.persisted) return;
    if (Map.groupBy) refresh();
    else location.reload();
});
if (window.NavigationPrecommitController) {
    remember();
    navigation.addEventListener("navigate", onNavigate);
    addEventListener("submit", onSubmit, true);
    const stream = document.querySelector('link[rel="alternate"][type="text/event-stream"]');
    if (stream) listen(stream.href);
}
