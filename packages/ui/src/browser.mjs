// Browser host for compiled Aiv UI. The document and every replacement form
// come from the same checked SSR presenter. The host never evaluates view
// source or interprets a field value as HTML, a URL or a selector.
async function aivConnect() {
    const path = location.pathname;
    const bar = document.querySelector("main > .aiv-live");
    const status = document.getElementById("aiv-status");
    const discard = document.getElementById("aiv-discard");
    const autosave = document.getElementById("aiv-autosave");
    const revision = document.querySelector("main > header span");
    const logout = document.querySelector("footer form");
    let form = document.querySelector("main > form.editor");
    if (location.protocol !== "https:" || !bar || !form || form.getAttribute("action") !== path) return;

    const post = (body, signal, redirect = "error") => ({
        method: "POST", credentials: "same-origin", mode: "same-origin", cache: "no-store",
        headers: {"Content-Type": "application/x-www-form-urlencoded"},
        body: new URLSearchParams(body).toString(), signal, redirect
    });
    const parse = html => new DOMParser().parseFromString(html, "text/html");
    const fields = element => Array.from(element.querySelectorAll("input[type=text],textarea,select"));
    const control = name => fields(form).find(node => node.name === name);
    const hidden = name => form.querySelector('input[type="hidden"][name="' + name + '"]');
    const capture = () => ({
        version: hidden("version").value, csrf: hidden("csrf").value,
        fields: Object.fromEntries(fields(form).map(input => [input.name, input.value]))
    });
    const equal = (a, b) => Object.keys(a).every(name => a[name] === b[name]);
    const conflict = () => document.querySelector("main > .conflict");
    const validVersion = value => typeof value === "string" && /^[1-9][0-9]{0,18}$/.test(value);
    const live = bar.dataset.live;
    let cursor = bar.dataset.cursor;
    let writable = !!cursor;
    let draft = aivDraft(path, bar.dataset.draft);
    delete bar.dataset.draft;
    delete bar.dataset.live;
    delete bar.dataset.cursor;
    let base = capture(), latest = base.version;
    let review = !!conflict(), dirty = review, restored = false;
    let connected = false, closed = false, saving = false, received = false, composing = false;
    let stored = true, failures = 0, writes = 0, changes = 0;
    let stream, reconnect, pulse, watchdog, presence, timer, errorText = "";
    let suspended = false, auto = false, debounce, reviewBase, awaitingFrame = true;
    bar.hidden = false;

    // Opt in per tab, only on a clean revision. A network gap never
    // becomes implicit permission to submit a recovered or uncertain edit.
    function automatic(enabled) {
        clearTimeout(debounce);
        auto = enabled;
        autosave.setAttribute("aria-pressed", String(auto));
        autosave.textContent = auto ? "Autosave on" : "Autosave off";
    }
    function scheduleSave() {
        clearTimeout(debounce);
        const delay = () => aivAutosave(auto, connected, dirty, review,
            !writable || composing || saving || closed || suspended || awaitingFrame);
        const wait = delay();
        if (wait) debounce = setTimeout(() => {
            if (delay()) form.requestSubmit();
        }, wait);
    }
    autosave.addEventListener("click", () => {
        if (auto || (connected && writable && !dirty && !saving && !review)) automatic(!auto);
        display();
    });
    function display() {
        if (closed) return;
        const state = aivState(connected, dirty, review, restored, writable);
        const offline = dirty ? "Offline. Your draft is still here." : "Offline. Reconnecting…";
        const text = {
            online: writable ? "Live" : "Live · Read only",
            offline: received ? offline : "Connecting…",
            pending: stored ? "Draft saved in this tab" : "Unsaved changes",
            review: conflict() ? "Review the differences before saving." :
                "Revision " + latest + " is available. Save to compare your draft.",
            restored: "Draft restored in this tab"
        };
        let message = saving ? "Saving…" : errorText || text[state];
        if (!stored && dirty && !saving) message += " Keep this tab open.";
        if (status.textContent !== message) status.textContent = message;
        status.dataset.state = state;
        discard.hidden = !dirty || saving;
        if (!connected || !writable || review) automatic(false);
        autosave.hidden = !writable || !connected || (!auto && (dirty || review || saving));
    }

    function erase() {
        ++writes;
        reviewBase = undefined;
        draft.clear();
        dirty = restored = review = false;
        stored = true;
        errorText = "";
    }

    function remember() {
        if (!writable || closed || !dirty) return;
        const ticket = ++writes;
        stored = false;
        // Only the open comparison may confirm against the current row.
        // On reload, present a fresh comparison using the earlier revision.
        draft.write({...capture(), ...reviewBase}).then(ok => {
            if (ticket === writes) {
                stored = ok;
                display();
            }
        });
    }

    function halt() {
        automatic(false);
        clearTimeout(reconnect);
        clearTimeout(watchdog);
        clearTimeout(timer);
        clearInterval(pulse);
        stream?.abort();
        presence?.abort();
        aivCursors(form, []);
    }

    function denied() {
        closed = true;
        halt();
        erase();
        Element.prototype.remove.call(form);
        conflict()?.remove();
        revision.textContent = "";
        discard.hidden = autosave.hidden = true;
        status.dataset.state = "denied";
        status.textContent = "Access ended. Sign out to start a new session.";
    }

    // Only transplant nodes from the fixed same-origin presenter, never
    // serialized local data. Preserve keyboard focus and the editing viewport.
    function replace(document, version, keepFocus) {
        const next = document.querySelector("form.editor");
        if (!next || next.getAttribute("action") !== path ||
            next.querySelector('input[name="version"]')?.value !== version ||
            next.querySelector("script,style,iframe,object,embed,link,svg,math")) throw Error();
        const focus = Node.prototype.contains.call(form, window.document.activeElement) && window.document.activeElement;
        const groups = Array.from(form.querySelectorAll("details"), item => item.open);
        next.querySelectorAll("details").forEach((item, index) => { item.open = !!groups[index]; });
        aivCursors(form, []);
        conflict()?.remove();
        form.replaceWith(next);
        form = next;
        const notice = document.querySelector("aside.conflict");
        if (notice) Element.prototype.before.call(form, notice);
        revision.textContent = "Revision " + version;
        base = capture();
        if (focus && keepFocus) {
            const field = control(focus.name);
            if (field) {
                field.focus({preventScroll: true});
                if (field.setSelectionRange) field.setSelectionRange(focus.selectionStart, focus.selectionEnd);
                field.scrollTop = focus.scrollTop;
                field.scrollLeft = focus.scrollLeft;
            }
        }
    }

    async function recover(frame, connection) {
        const previous = changes;
        const local = await draft.read();
        if (!local || closed || connection !== stream || saving) return;
        const valid = validVersion(local.version) && /^[a-f0-9]{64}$/.test(local.csrf) &&
            local.fields && Object.keys(local.fields).length === fields(form).length &&
            fields(form).every(input => typeof local.fields[input.name] === "string");
        if (!aivRestore(frame.writable, dirty || changes !== previous, !!valid,
                        valid && BigInt(local.version) > BigInt(frame.version))) return;
        if (equal(base.fields, local.fields) && base.version === local.version) return erase();
        for (const input of fields(form)) input.value = local.fields[input.name];
        // An older draft must be submitted with its original revision and
        // original server token. Never pretend that it started at the latest.
        hidden("version").value = local.version;
        hidden("csrf").value = local.csrf;
        revision.textContent = "Revision " + local.version;
        restored = dirty = true;
    }

    async function frameReceived(frame, connection) {
        if (frame.denied) return denied();
        if (!validVersion(frame.version) || typeof frame.writable !== "boolean" ||
            !Array.isArray(frame.peers)) throw Error();
        if (BigInt(frame.version) < BigInt(latest)) return;
        if (!received) await recover(frame, connection);
        if (closed || connection !== stream) return;
        const resumed = awaitingFrame;
        awaitingFrame = false;
        connected = received = true;
        failures = 0;
        latest = frame.version;
        if (saving && frame.writable) return;
        const newer = BigInt(latest) > BigInt(hidden("version").value);
        const action = aivSnapshot(dirty || composing, newer, frame.writable);
        if (action === 3 && writable) {
            // Loss of edit authority takes precedence over unsaved work.
            erase();
            writable = false;
            cursor = undefined;
            presence?.abort();
            form.querySelector("button.primary")?.remove();
            for (const input of fields(form)) input.disabled = true;
        } else if (frame.writable && !writable) {
            // A promotion needs a fresh authenticated document for the keys.
            const reply = await fetch(path, {mode: "same-origin", cache: "no-store", redirect: "error"});
            if (reply.status === 403) return denied();
            if (!reply.ok) throw Error();
            const page = parse(await reply.text());
            if (closed || connection !== stream) return;
            const config = page.querySelector(".aiv-live")?.dataset;
            if (config?.live !== live || !config.cursor || !config.draft) throw Error();
            latest = page.querySelector('form.editor input[name="version"]').value;
            replace(page, latest, false);
            writable = true;
            cursor = config.cursor;
            draft = aivDraft(path, config.draft);
        }
        if (action === 1 || (action === 3 && frame.html)) {
            if (!frame.html) throw Error();
            if (action === 3) erase();
            replace(parse(frame.html), latest, true);
            restored = review = false;
        } else if (action === 2) {
            review = true;
        }
        aivCursors(form, newer && dirty ? [] : frame.peers);
        display();
        if (resumed) scheduleSave();
    }

    function disconnected() {
        connected = false;
        aivCursors(form, []);
        display();
    }

    async function connect() {
        if (closed || suspended) return;
        clearTimeout(reconnect);
        stream?.abort();
        const connection = stream = new AbortController();
        const beat = () => {
            clearTimeout(watchdog);
            watchdog = setTimeout(() => connection.abort(), 6500);
        };
        beat();
        // Refresh before the listener's hard limit. Wait for authorization
        // before any automatic save. An unexpected EOF is a disconnect.
        awaitingFrame = true;
        reconnect = setTimeout(connect, 55000);
        try {
            const result = await fetch(path + "/live", post({csrf: live}, connection.signal));
            if (result.status === 403) return denied();
            if (!result.ok || !result.headers.get("content-type")?.startsWith("text/event-stream")) throw Error();
            const reader = result.body.pipeThrough(new TextDecoderStream()).getReader();
            let pending = "";
            while (!closed && stream === connection) {
                const {done, value} = await reader.read();
                if (done) break;
                if (stream !== connection || closed) return;
                pending += value;
                if (pending.length > 2 * 1024 * 1024) throw Error();
                let end;
                while ((end = pending.indexOf("\n\n")) !== -1) {
                    const line = pending.slice(0, end);
                    pending = pending.slice(end + 2);
                    if (!line.startsWith("data:")) continue;
                    beat();
                    await frameReceived(JSON.parse(line.slice(5)), connection);
                    if (closed || stream !== connection) return;
                }
            }
        } catch { /* Retry only the authorized read stream. */ }
        finally {
            connection.abort();
            if (stream === connection && !closed && !suspended) {
                clearTimeout(watchdog);
                clearTimeout(reconnect);
                disconnected();
                reconnect = setTimeout(connect, aivRetry(failures++));
            }
        }
    }

    function announce() {
        if (!connected || !writable || closed || suspended || saving || presence || review) return;
        const node = document.activeElement;
        const selected = !document.hidden && fields(form).includes(node) && node.setSelectionRange;
        const field = selected ? node.name : "";
        // Cursors describe positions only. Clamp offsets to the committed
        // text so the protocol cannot reveal the size of an unsent addition.
        const text = base.fields[field] || "";
        const offset = n => {
            let at = Math.min(n || 0, text.length);
            if (at && /[\uDC00-\uDFFF]/.test(text.charAt(at))) --at;
            return at;
        };
        const data = {csrf: cursor, version: base.version, field,
            start: selected ? offset(node.selectionStart) : 0,
            end: selected ? offset(node.selectionEnd) : 0};
        const request = presence = new AbortController();
        const limit = setTimeout(() => request.abort(), 3500);
        fetch(path + "/cursor", post(data, request.signal))
            .catch(() => {}).finally(() => {
                clearTimeout(limit);
                if (presence === request) presence = null;
            });
    }
    function moved() {
        clearTimeout(timer);
        timer = setTimeout(announce, 85);
    }
    for (const event of ["selectionchange", "focusin", "focusout", "visibilitychange", "keyup", "pointerup"]) {
        document.addEventListener(event, moved);
    }
    pulse = setInterval(announce, 2000);
    document.addEventListener("compositionstart", () => { composing = true; });
    document.addEventListener("compositionend", () => {
        composing = false;
        if (!dirty && review) connect();
        scheduleSave();
    });
    document.addEventListener("input", event => {
        if (!Node.prototype.contains.call(form, event.target) || closed || !writable) return;
        ++changes;
        errorText = "";
        dirty = saving || !!conflict() || !equal(capture().fields, base.fields);
        if (dirty) remember();
        else {
            // Reverting an old restored draft also restores today's token.
            hidden("version").value = base.version;
            hidden("csrf").value = base.csrf;
            revision.textContent = "Revision " + base.version;
            erase();
            if (latest !== base.version) connect();
        }
        display();
        moved();
        scheduleSave();
    });
    document.addEventListener("submit", async event => {
        if (event.target === logout) {
            closed = true;
            halt();
            erase();
            return;
        }
        if (event.target !== form) return;
        event.preventDefault();
        if (closed || saving || !writable || composing) return;
        clearTimeout(debounce);
        const before = changes;
        const submitted = capture();
        const data = new FormData(form);
        saving = true;
        display();
        const controller = new AbortController();
        const limit = setTimeout(() => controller.abort(), 12000);
        const submit = form.querySelector("button.primary");
        if (submit) submit.disabled = true;
        try {
            const response = await fetch(path, post(data, controller.signal, "follow"));
            if (closed || !writable) return;
            if (response.status !== 409 && !response.ok) {
                automatic(false);
                errorText = "Save refused. Check your fields and access.";
                return;
            }
            const page = parse(await response.text());
            if (closed || !writable) return;
            if (page.querySelector("form.login")) return denied();
            if (page.querySelector(".aiv-live")?.dataset.live !== live) throw Error();
            const saved = page.querySelector('form.editor input[name="version"]').value;
            const pending = before !== changes;
            // Keep typing while the server votes. Carry the newer input
            // forward only for our own single acknowledged, exact revision.
            const next = page.querySelector("form.editor");
            if (pending && response.ok && BigInt(saved) === BigInt(submitted.version) + 1n &&
                BigInt(saved) >= BigInt(latest) && fields(next).every(
                    node => submitted.fields[node.name] === node.value)) {
                latest = saved;
                const current = capture();
                const focus = document.activeElement;
                const selection = focus.setSelectionRange && [focus.selectionStart, focus.selectionEnd];
                replace(page, saved, true);
                for (const input of fields(form)) input.value = current.fields[input.name];
                if (selection) control(focus.name)?.setSelectionRange(...selection);
                erase();
                dirty = !equal(current.fields, base.fields);
                if (dirty) remember();
                return;
            }
            if (pending || BigInt(saved) < BigInt(latest)) {
                dirty = review = true;
                remember();
                latest = BigInt(saved) > BigInt(latest) ? saved : latest;
                errorText = "A newer edit is waiting. Compare before saving again.";
                return;
            }
            latest = saved;
            replace(page, saved, auto);
            if (response.status === 409) {
                reviewBase = {version: submitted.version, csrf: submitted.csrf};
                dirty = review = true;
                errorText = "";
                remember();
                conflict()?.scrollIntoView({block: "nearest"});
            } else erase();
        } catch {
            // A lost response can mean a committed write. Never replay it.
            if (before !== changes && writable && !closed) {
                dirty = review = true;
                remember();
            }
            errorText = "Save not confirmed. Your draft is still here.";
            disconnected();
        } finally {
            clearTimeout(limit);
            if (submit) submit.disabled = false;
            saving = false;
            display();
            if (!closed && !connected) connect();
            if (before !== changes) scheduleSave();
        }
    });

    discard.addEventListener("click", async () => {
        if (closed || saving) return;
        automatic(false);
        const before = changes;
        try {
            const response = await fetch(path, {mode: "same-origin", redirect: "error", cache: "no-store"});
            if (!response.ok) throw Error();
            const page = parse(await response.text());
            if (closed || before !== changes || saving || page.querySelector(".aiv-live")?.dataset.live !== live) return;
            const version = page.querySelector('form.editor input[name="version"]').value;
            if (BigInt(version) < BigInt(latest)) throw Error();
            latest = version;
            replace(page, version, false);
            erase();
            connect();
        } catch { errorText = "Reconnect before discarding."; }
        display();
    });
    document.addEventListener("click", event => {
        if (event.target.closest(".conflict a")) {
            event.preventDefault();
            discard.click();
        }
    });
    window.addEventListener("offline", () => { stream?.abort(); disconnected(); });
    window.addEventListener("online", connect);
    window.addEventListener("pagehide", () => { suspended = true; halt(); });
    window.addEventListener("pageshow", event => {
        if (event.persisted) {
            suspended = false;
            pulse = setInterval(announce, 2000);
            connect();
        }
    });
    if (dirty) remember();
    display();
    connect();
}
aivConnect();
