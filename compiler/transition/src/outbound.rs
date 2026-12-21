// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Operator-approved HTTPS destinations and request templates. A call that is
//! absent from this table has no client, so no source text can approve it.
use super::{Diagnostic, manifest::service_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
    pub host: String,
    #[serde(default = "https")]
    pub port: u16,
    /// Total budget for resolution, handshake, request and reply.
    pub timeout_ms: u32,
    pub max_bytes: u32,
    /// Name of the environment variable that holds a bearer credential.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret_env: Option<String>,
    /// Reach a local test double, and only a loopback address.
    #[serde(default)]
    pub test_loopback: bool,
    pub calls: BTreeMap<String, Call>,
}

/// Operations that settle one external effect whose reply can be lost.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Payment {
    pub charge: String,
    pub lookup: String,
    pub event: String,
    pub review: String,
    /// How long the provider honors an idempotency key.
    pub key_seconds: u32,
    /// Name of the environment variable that holds the event signing secret.
    pub webhook_env: String,
}

/// Inputs named in the path or a header go there. The rest form the JSON body.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub method: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub inputs: Vec<String>,
    pub reply: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    String,
    Int,
    Bool,
}

pub enum Piece {
    Text(String),
    Input(usize),
}

/// The checked template. Each input index has exactly one place in the request.
pub struct Template {
    pub inputs: Vec<(String, Kind)>,
    pub path: Vec<Piece>,
    pub headers: Vec<(String, usize)>,
    pub body: Vec<usize>,
    pub reply: Vec<(String, Kind)>,
}

fn https() -> u16 {
    443
}

fn fields(rows: &[String]) -> Option<Vec<(String, Kind)>> {
    let mut seen = BTreeSet::new();
    rows.iter()
        .map(|row| {
            let (name, kind) = row.split_once(':')?;
            let kind = match kind {
                "String" => Kind::String,
                "Int" => Kind::Int,
                "Bool" => Kind::Bool,
                _ => return None,
            };
            (service_name(name) && seen.insert(name)).then(|| (name.to_owned(), kind))
        })
        .collect()
}

/// `charge_card` returns a `ChargeCardReply`.
pub fn reply_type(call: &str) -> String {
    let mut name = String::new();
    for word in call.split('_') {
        let mut letters = word.chars();
        name.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        name.push_str(letters.as_str());
    }
    name + "Reply"
}

fn dns_name(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
        // A numeric final label could be read as an address.
        && host
            .rsplit('.')
            .next()
            .is_some_and(|last| last.starts_with(|c: char| c.is_ascii_lowercase()))
}

impl Call {
    fn pieces(&self, find: impl Fn(&str) -> Option<usize>) -> Option<Vec<Piece>> {
        let plain = |text: &str| {
            text.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/-._~?&=".contains(&b))
        };
        let mut pieces = Vec::new();
        let mut rest = self.path.as_str();
        while let Some((text, tail)) = rest.split_once('{') {
            let (name, after) = tail.split_once('}')?;
            // A value fills a whole segment or query value. It is percent-encoded.
            if !plain(text)
                || !text.ends_with(['/', '='])
                || !(after.is_empty() || after.starts_with(['/', '?', '&']))
            {
                return None;
            }
            pieces.extend([Piece::Text(text.into()), Piece::Input(find(name)?)]);
            rest = after;
        }
        if !self.path.starts_with('/')
            || self.path.starts_with("//")
            || self.path.len() > 512
            || !plain(rest)
            || self.path.split(['/', '?']).any(|s| s == "." || s == "..")
        {
            return None;
        }
        pieces.push(Piece::Text(rest.into()));
        Some(pieces)
    }

    pub fn template(&self) -> Option<Template> {
        let inputs = fields(&self.inputs)?;
        let reply = fields(&self.reply)?;
        let text = |name: &str| {
            inputs
                .iter()
                .position(|(n, kind)| n == name && *kind == Kind::String)
        };
        let path = self.pieces(text)?;
        let headers = self
            .headers
            .iter()
            .map(|(name, input)| {
                let valid = (1..=64).contains(&name.len())
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    // The host owns framing, identity and authentication.
                    && !name.starts_with("proxy-")
                    && !matches!(
                        name.as_str(),
                        "accept"
                            | "accept-encoding"
                            | "authorization"
                            | "connection"
                            | "content-encoding"
                            | "content-length"
                            | "content-type"
                            | "cookie"
                            | "expect"
                            | "host"
                            | "keep-alive"
                            | "te"
                            | "trailer"
                            | "transfer-encoding"
                            | "upgrade"
                    );
                valid.then_some((name.clone(), text(input)?))
            })
            .collect::<Option<Vec<_>>>()?;
        let mut placed: Vec<_> = path
            .iter()
            .filter_map(|p| match p {
                Piece::Input(i) => Some(*i),
                Piece::Text(_) => None,
            })
            .chain(headers.iter().map(|(_, i)| *i))
            .collect();
        placed.sort_unstable();
        let distinct = placed.windows(2).all(|pair| pair[0] != pair[1]);
        let body: Vec<_> = (0..inputs.len()).filter(|i| !placed.contains(i)).collect();
        let method = match self.method.as_str() {
            "GET" | "DELETE" => body.is_empty(),
            "POST" | "PUT" | "PATCH" => true,
            _ => false,
        };
        (distinct && method && inputs.len() <= 16 && (1..=16).contains(&reply.len())).then_some(
            Template {
                inputs,
                path,
                headers,
                body,
                reply,
            },
        )
    }
}

pub(crate) fn validate(destinations: &BTreeMap<String, Destination>) -> Result<(), Diagnostic> {
    for (name, d) in destinations {
        if !service_name(name) {
            return Err(Diagnostic::project(
                "N101",
                "Name each [outbound.name] with one lowercase identifier.",
            ));
        }
        let invalid =
            |message: &str| Diagnostic::project("N101", format!("outbound.{name} · {message}"));
        if !dns_name(&d.host) {
            return Err(invalid(
                "Set host to one lowercase DNS name. Omit the scheme, port, path, credentials, wildcards and numeric addresses.",
            ));
        }
        if d.port == 0
            || !(1..=60_000).contains(&d.timeout_ms)
            || !(1..=1_048_576).contains(&d.max_bytes)
        {
            return Err(invalid(
                "Set timeout_ms from 1 to 60000 and max_bytes from 1 to 1048576. Omit port for 443.",
            ));
        }
        let mut types = BTreeSet::new();
        if !(1..=32).contains(&d.calls.len())
            || !d
                .calls
                .keys()
                .all(|call| service_name(call) && types.insert(reply_type(call)))
        {
            return Err(invalid(
                "Declare 1 to 32 calls with distinct lowercase names in [outbound.name.calls.name].",
            ));
        }
        for (call, spec) in &d.calls {
            if spec.template().is_none() {
                return Err(invalid(&format!(
                    "Invalid template for {call}. Use GET, POST, PUT, PATCH or DELETE and an absolute path. Declare inputs and reply as ['name:String'] with String, Int or Bool. Place each input once, as a String in {{name}} or a header, or in the JSON body of a POST, PUT or PATCH."
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::manifest;

    fn check(outbound: &str) -> Result<crate::Manifest, crate::Diagnostic> {
        manifest(&format!(
            "edition = 4\nentry = 'main'\n[modules.main]\nexports = ['main']\n{outbound}"
        ))
    }

    const PAYMENTS: &str = "[outbound.payments]\nhost = 'pay.example.test'\ntimeout_ms = 1000\nmax_bytes = 4096\nsecret_env = 'PAY_TOKEN'\n[outbound.payments.calls.charge]\nmethod = 'POST'\npath = '/v1/{order}/charges?mode={mode}'\nheaders = { idempotency-key = 'key' }\ninputs = ['key:String', 'order:String', 'mode:String', 'amount:Int']\nreply = ['id:String', 'paid:Bool']\n";

    #[test]
    fn every_input_has_one_approved_place() {
        let m = check(PAYMENTS).unwrap();
        let destination = &m.outbound["payments"];
        assert_eq!(destination.port, 443);
        assert!(!destination.test_loopback);
        let template = destination.calls["charge"].template().unwrap();
        assert_eq!(template.body, [3]);
        assert_eq!(template.headers, [("idempotency-key".to_string(), 0)]);
    }

    #[test]
    fn invalid_destinations_never_reach_the_generator() {
        for (from, to) in [
            ("pay.example.test", "https://pay.example.test"),
            ("pay.example.test", "pay.example.test:443"),
            ("pay.example.test", "user@pay.example.test"),
            ("pay.example.test", "*.example.test"),
            ("pay.example.test", "169.254.169.254"),
            ("pay.example.test", "0x7f000001"),
            ("pay.example.test", "Pay.example.test"),
            ("timeout_ms = 1000", "timeout_ms = 0"),
            ("max_bytes = 4096", "max_bytes = 1048577"),
            ("max_bytes = 4096", "max_bytes = 4096\nport = 0"),
            ("'POST'", "'CONNECT'"),
            ("'POST'", "'post'"),
            // A GET has no body for the remaining input.
            ("'POST'", "'GET'"),
            ("/v1/{order}", "v1/{order}"),
            ("/v1/{order}", "//evil.test/{order}"),
            ("/v1/{order}", "/v1/../{order}"),
            ("/v1/{order}", "/v1/x{order}"),
            ("/v1/{order}", "/v1/{order}{order}"),
            ("/v1/{order}", "/v1/{missing}"),
            ("/v1/{order}", "/v1/{amount}"),
            ("/v1/{order}", "/v1/a b/{order}"),
            ("mode={mode}", "mode={order}"),
            ("idempotency-key", "authorization"),
            ("idempotency-key", "host"),
            ("idempotency-key", "Idempotency-Key"),
            ("'amount:Int'", "'amount:Float'"),
            ("'amount:Int'", "'key:Int'"),
            ("['id:String', 'paid:Bool']", "[]"),
        ] {
            let source = PAYMENTS.replacen(from, to, 1);
            assert_ne!(source, PAYMENTS, "{from}");
            let error = check(&source).err().unwrap_or_else(|| panic!("{to}"));
            assert_eq!(error.code, "N101", "{to}: {error:?}");
        }
    }

    #[test]
    fn shape_errors_never_quote_the_manifest() {
        for source in [
            PAYMENTS.replace("secret_env", "secret"),
            PAYMENTS.replace("'PAY_TOKEN'", "['synthetic-credential']"),
            PAYMENTS.replace("timeout_ms = 1000\n", ""),
            PAYMENTS.replace("max_bytes = 4096\n", ""),
            PAYMENTS.replace("'PAY_TOKEN'", "synthetic-credential"),
        ] {
            let error = check(&source).err().unwrap();
            assert!(!error.message.contains("synthetic"), "{error:?}");
            assert!(!error.message.contains("PAY_TOKEN"), "{error:?}");
        }
    }

    #[test]
    fn outbound_requires_edition_four() {
        let source =
            format!("edition = 3\nentry = 'main'\n[modules.main]\nexports = ['main']\n{PAYMENTS}");
        assert_eq!(manifest(&source).err().unwrap().code, "N101");
    }
}
