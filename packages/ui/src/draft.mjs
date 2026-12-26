// Browser storage for one authenticated editor. The server derives a fresh
// page key for each session. No key or plaintext fallback goes into storage.
function aivDraft(path, keyHex) {
    const lifetime = 15 * 60 * 1000;
    const limit = 128 * 1024;
    let slot, expiry, pending;
    let generation = 0;

    function encode(bytes) {
        let text = "";
        for (let i = 0; i < bytes.length; i += 8192) {
            text += String.fromCharCode(...bytes.subarray(i, i + 8192));
        }
        return btoa(text);
    }

    const ready = (async () => {
        if (typeof keyHex !== "string" || !/^[a-f0-9]{64}$/i.test(keyHex) ||
            typeof path !== "string" || !path || location.protocol !== "https:") return null;
        const encoder = new TextEncoder();
        const additionalData = encoder.encode("aiv.draft.v1\0" + location.origin + "\0" + path);
        const raw = Uint8Array.from(keyHex.match(/../g), pair => parseInt(pair, 16));
        keyHex = "";
        const key = await crypto.subtle.importKey("raw", raw, "AES-GCM", false, ["encrypt", "decrypt"]);
        const handle = new Uint8Array(additionalData.length + raw.length);
        handle.set(additionalData);
        handle.set(raw, additionalData.length);
        raw.fill(0);
        const digest = await crypto.subtle.digest("SHA-256", handle);
        handle.fill(0);
        slot = "aiv.draft.v1." + encode(new Uint8Array(digest));
        return {key, additionalData};
    })().catch(() => null);

    function remove(value) {
        try {
            if (slot && (value === undefined || sessionStorage.getItem(slot) === value)) {
                sessionStorage.removeItem(slot);
            }
        } catch { /* Storage may have been disabled since the last edit. */ }
    }

    function expire(value, remaining) {
        clearTimeout(expiry);
        expiry = setTimeout(() => remove(value), remaining);
    }

    function clear() {
        ++generation;
        pending = undefined;
        clearTimeout(expiry);
        if (slot) remove();
        else ready.then(() => remove());
    }

    async function store(draft, ticket) {
        try {
            // Snapshot input synchronously so a later edit cannot change it.
            const time = Date.now();
            const data = new TextEncoder().encode(JSON.stringify({time, draft}));
            if (data.length > limit) return false;
            const context = await ready;
            if (!context || ticket !== generation) return false;
            const iv = crypto.getRandomValues(new Uint8Array(12));
            const encrypted = await crypto.subtle.encrypt(
                {name: "AES-GCM", iv, additionalData: context.additionalData}, context.key, data
            );
            const value = encode(iv) + encode(new Uint8Array(encrypted));
            const age = Date.now() - time;
            if (ticket !== generation || value.length > limit || age < 0 || age >= lifetime) return false;
            sessionStorage.setItem(slot, value);
            expire(value, lifetime - age);
            return true;
        } catch {
            return false;
        }
    }

    function write(draft) {
        pending = store(draft, ++generation);
        return pending;
    }

    async function read() {
        const ticket = generation;
        let value;
        try {
            await pending;
            const context = await ready;
            if (!context || ticket !== generation) return null;
            value = sessionStorage.getItem(slot);
            if (value === null) return null;
            if (value.length > limit) {
                remove(value);
                return null;
            }
            // The 12-byte IV occupies exactly 16 base64 characters without padding.
            const bytes = Uint8Array.from(atob(value), c => c.charCodeAt(0));
            const data = await crypto.subtle.decrypt(
                {name: "AES-GCM", iv: bytes.subarray(0, 12), additionalData: context.additionalData},
                context.key, bytes.subarray(12)
            );
            if (ticket !== generation || sessionStorage.getItem(slot) !== value) return null;
            const {time, draft} = JSON.parse(new TextDecoder("utf-8", {fatal: true}).decode(data));
            const age = Date.now() - time;
            if (!Number.isSafeInteger(time) || age < 0 || age >= lifetime ||
                !draft || typeof draft !== "object" || Array.isArray(draft)) {
                remove(value);
                return null;
            }
            expire(value, lifetime - age);
            return draft;
        } catch {
            if (ticket === generation && value != null) remove(value);
            return null;
        }
    }

    return {read, write, clear};
}
