#![cfg(feature = "server")]
//! People and their grants as rows of a namespace: what the database allows by
//! itself, and what a service answers.
#![cfg(unix)]

mod leaks;
mod projects;
#[path = "fixtures/startup.rs"]
mod startup;

mod people_postgres {
    mod about;
    mod activations;
    mod erase;
    mod keys;
    mod kinds;
    mod left;
    mod numbers;
    mod pages;
    mod persons;
    mod preview;
    mod rows;
    mod service;
    mod shown;
    mod two;
}
