// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! HTTP routing, response encoding and HTTPS listener templates for Aiv.
//! The Kit selects fragments and supplies their order and generated bindings.

pub const HTTPS: &str = include_str!("../https.hrl");
pub const WEB: &str = include_str!("../web.hrl");
pub const WEB_CODEC: &str = include_str!("../web_codec.hrl");

/// File names relative to this package and the exact sources embedded in the Kit.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("https.hrl", HTTPS),
    ("web.hrl", WEB),
    ("web_codec.hrl", WEB_CODEC),
];
