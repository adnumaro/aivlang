// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Send one approved call for each selected commit. The queue is the existing
//! dispatcher. The program only builds requests and reads outcomes.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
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
    /// Escalate an unknown delivery to a person after this time.
    pub deadline_seconds: u32,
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
