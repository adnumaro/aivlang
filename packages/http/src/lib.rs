// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! HTTP routing, response encoding and HTTPS listener templates for Aiv.
//! The Kit selects fragments and supplies their order and generated bindings.

pub const ACTS: &str = include_str!("../acts.hrl");
pub const HTTPS: &str = include_str!("../https.hrl");
pub const LISTEN: &str = include_str!("../listen.hrl");
pub const PAGES: &str = include_str!("../pages.hrl");
/// Runs in a browser, and puts the next version of a page over the open one.
pub const SCRIPT: &str = include_str!("../page.mjs");
pub const WEB: &str = include_str!("../web.hrl");
pub const WEB_CODEC: &str = include_str!("../web_codec.hrl");

/// File names relative to this package and the exact sources embedded in the Kit.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("acts.hrl", ACTS),
    ("https.hrl", HTTPS),
    ("listen.hrl", LISTEN),
    ("pages.hrl", PAGES),
    ("web.hrl", WEB),
    ("web_codec.hrl", WEB_CODEC),
];
