//! Source trait abstracts the package backend (pacman, libalpm, etc.).

use anyhow::Result;
use indexmap::IndexMap;
use std::collections::BTreeSet;

use crate::model::{Package, RemoveFlags};

/// Backend contract used by the app.
pub trait Source: Send {
    fn list_installed(&self) -> Result<Vec<String>>;
    fn query_packages(&self, names: &[String]) -> Result<IndexMap<String, Package>>;
    fn preview_remove(&self, flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<Vec<String>>;
    fn run_remove(&self, flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<i32>;
}
