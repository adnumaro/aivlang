// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Send one approved call for each selected commit. The queue is the existing
//! dispatcher. The program only builds requests and reads outcomes.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    /// The form that says all of this, as queue/payment.
    pub form: String,
    /// Enum field and tag of the committed record, such as "stage=Pending".
    pub on: String,
    /// Other tags of that field that a person may write in a guarded service.
    /// Every tag that is not named here records an outcome and is the queue's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<String>,
    pub send: Exchange,
    /// A read-only call that can settle a delivery with an unknown outcome.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lookup: Option<Exchange>,
    /// More calls, each under another tag of the same field. One field means
    /// that a record waits for one call at a time.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub also: BTreeMap<String, Route>,
    /// Escalate an unknown delivery to a person after this time.
    pub deadline_seconds: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub send: Exchange,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lookup: Option<Exchange>,
}

impl Delivery {
    /// The field and the tag of the first call.
    pub fn selector(&self) -> Option<(&str, &str)> {
        self.on.split_once('=')
    }

    /// Each tag that asks for a call, with that call and its lookup. The one
    /// in `on` comes first.
    pub fn routes(&self) -> Vec<(&str, &Exchange, Option<&Exchange>)> {
        let first = self.selector().map_or("", |(_, tag)| tag);
        std::iter::once((first, &self.send, self.lookup.as_ref()))
            .chain(
                self.also
                    .iter()
                    .map(|(tag, route)| (tag.as_str(), &route.send, route.lookup.as_ref())),
            )
            .collect()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    /// An approved call, `destination.call`.
    pub call: String,
    /// The String input of that call which carries the delivery's own key.
    pub key: String,
    /// Pure `(String, T) -> CallInput`. The text identifies the delivery.
    pub request: String,
    /// Pure `(T, Outcome) -> T`.
    pub settle: String,
}
