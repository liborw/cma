//! pacman-backed implementation of `Source`.

use anyhow::Result;
use indexmap::IndexMap;
use std::collections::BTreeSet;

use crate::model::{Package, RemoveFlags};

use super::pacman;
use super::source::Source;

pub struct PacmanSource;

impl Source for PacmanSource {
    fn list_installed(&self) -> Result<Vec<String>> {
        pacman::list_installed()
    }
    fn query_packages(&self, names: &[String]) -> Result<IndexMap<String, Package>> {
        pacman::query_packages(names)
    }
    fn preview_remove(&self, flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<Vec<String>> {
        pacman::preview_remove(flags, targets)
    }
    fn run_remove(&self, flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<i32> {
        pacman::run_remove(flags, targets)
    }
}
