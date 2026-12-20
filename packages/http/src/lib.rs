// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! HTTP routing, response encoding and HTTPS listener templates for Aiv.
//! The Kit selects fragments and supplies their order and generated bindings.

pub const HTTPS: &str = include_str!("../https.hrl");
pub const SSR: &str = include_str!("../ssr.hrl");
pub const SSR_FORM: &str = include_str!("../ssr_form.hrl");
pub const SSR_HTML: &str = include_str!("../ssr_html.hrl");
pub const SSR_PRESENCE: &str = include_str!("../ssr_presence.hrl");
pub const SSR_SESSIONS: &str = include_str!("../ssr_sessions.hrl");
pub const SSR_STREAM: &str = include_str!("../ssr_stream.hrl");
pub const SSR_SYNC: &str = include_str!("../ssr_sync.hrl");
pub const WEB: &str = include_str!("../web.hrl");
pub const WEB_CODEC: &str = include_str!("../web_codec.hrl");

/// File names relative to this package and the exact sources embedded in the Kit.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("https.hrl", HTTPS),
    ("ssr.hrl", SSR),
    ("ssr_form.hrl", SSR_FORM),
    ("ssr_html.hrl", SSR_HTML),
    ("ssr_presence.hrl", SSR_PRESENCE),
    ("ssr_sessions.hrl", SSR_SESSIONS),
    ("ssr_stream.hrl", SSR_STREAM),
    ("ssr_sync.hrl", SSR_SYNC),
    ("web.hrl", WEB),
    ("web_codec.hrl", WEB_CODEC),
];
