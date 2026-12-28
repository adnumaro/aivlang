// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! HTTP routing, response encoding and HTTPS listener templates for Aiv.
//! The Kit selects fragments and supplies their order and generated bindings.

pub const ACTS: &str = include_str!("../acts.hrl");
pub const HTTPS: &str = include_str!("../https.hrl");
/// The addresses in JSON of a service with kinds of record.
pub const KINDS: &str = include_str!("../kinds.hrl");
pub const LISTEN: &str = include_str!("../listen.hrl");
pub const PAGES: &str = include_str!("../pages.hrl");
/// Runs in a browser, and puts the next version of a page over the open one.
pub const SCRIPT: &str = include_str!("../page.mjs");
pub const WEB: &str = include_str!("../web.hrl");
pub const WEB_ANSWER: &str = include_str!("../web_answer.hrl");
pub const WEB_CODEC: &str = include_str!("../web_codec.hrl");

/// File names relative to this package and the exact sources embedded in the Kit.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("acts.hrl", ACTS),
    ("https.hrl", HTTPS),
    ("kinds.hrl", KINDS),
    ("listen.hrl", LISTEN),
    ("pages.hrl", PAGES),
    ("web.hrl", WEB),
    ("web_answer.hrl", WEB_ANSWER),
    ("web_codec.hrl", WEB_CODEC),
];
