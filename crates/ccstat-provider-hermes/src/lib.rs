//! Hermes Agent provider for ccstat
//!
//! This crate implements the provider trait for Hermes Agent, which keeps its
//! usage in SQLite databases (`state.db`). It is an optional dependency of the
//! `ccstat` binary, enabled by the `hermes` cargo feature, because it pulls in
//! a bundled SQLite.

pub mod data_loader;

pub use data_loader::{DataLoader, has_data};
