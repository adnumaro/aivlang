// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

//! Server, storage and maintenance templates for Aiv workers.
//! The Kit selects fragments and supplies their order and generated bindings.

pub const ACCESS: &str = include_str!("../access.hrl");
pub const APPLY: &str = include_str!("../apply.hrl");
pub const COLLABORATION: &str = include_str!("../collaboration.hrl");
pub const CONTACT_STORE: &str = include_str!("../contact_store.hrl");
pub const DELIVERY: &str = include_str!("../delivery.hrl");
pub const DISPATCH_POOL: &str = include_str!("../dispatch_pool.hrl");
pub const DOCUMENTS: &str = include_str!("../documents.hrl");
pub const ERASE: &str = include_str!("../erase.hrl");
pub const FOLLOWERS: &str = include_str!("../followers.hrl");
pub const FOLLOWERS_SCHEMA: &str = include_str!("../followers_schema.hrl");
pub const GATE: &str = include_str!("../gate.hrl");
pub const IDENTITY: &str = include_str!("../identity.hrl");
pub const LEDGER: &str = include_str!("../ledger.hrl");
pub const MAINTENANCE: &str = include_str!("../maintenance.hrl");
pub const MOVE: &str = include_str!("../move.hrl");
pub const OWNED: &str = include_str!("../owned.hrl");
pub const PEOPLE: &str = include_str!("../people.hrl");
pub const POSTGRES: &str = include_str!("../postgres.hrl");
pub const REBALANCE: &str = include_str!("../rebalance.hrl");
pub const RECORDS: &str = include_str!("../records.hrl");
pub const RELATED: &str = include_str!("../related.hrl");
pub const REPARTITION: &str = include_str!("../repartition.hrl");
pub const SEAL: &str = include_str!("../seal.hrl");
pub const SESSION: &str = include_str!("../session.hrl");
pub const SHARDS: &str = include_str!("../shards.hrl");
pub const TRANSACTION: &str = include_str!("../transaction.hrl");
pub const TRANSFER: &str = include_str!("../transfer.hrl");
pub const TYPED: &str = include_str!("../typed.hrl");

/// File names relative to this package and the exact sources embedded in the Kit.
pub const TEMPLATES: &[(&str, &str)] = &[
    ("access.hrl", ACCESS),
    ("apply.hrl", APPLY),
    ("collaboration.hrl", COLLABORATION),
    ("contact_store.hrl", CONTACT_STORE),
    ("delivery.hrl", DELIVERY),
    ("dispatch_pool.hrl", DISPATCH_POOL),
    ("documents.hrl", DOCUMENTS),
    ("erase.hrl", ERASE),
    ("followers.hrl", FOLLOWERS),
    ("followers_schema.hrl", FOLLOWERS_SCHEMA),
    ("gate.hrl", GATE),
    ("identity.hrl", IDENTITY),
    ("ledger.hrl", LEDGER),
    ("maintenance.hrl", MAINTENANCE),
    ("move.hrl", MOVE),
    ("owned.hrl", OWNED),
    ("people.hrl", PEOPLE),
    ("postgres.hrl", POSTGRES),
    ("rebalance.hrl", REBALANCE),
    ("records.hrl", RECORDS),
    ("related.hrl", RELATED),
    ("repartition.hrl", REPARTITION),
    ("seal.hrl", SEAL),
    ("session.hrl", SESSION),
    ("shards.hrl", SHARDS),
    ("transaction.hrl", TRANSACTION),
    ("transfer.hrl", TRANSFER),
    ("typed.hrl", TYPED),
];
