#![cfg(feature = "alpm")]
use anyhow::{Result, bail};
use indexmap::IndexMap;
use std::collections::BTreeSet;
use crate::model::{Package, RemoveFlags};
use super::source::Source;

pub struct AlpmSource;

impl Source for AlpmSource {
    fn list_installed(&self) -> Result<Vec<String>> { bail!("alpm backend not implemented yet"); }
    fn query_packages(&self, _names: &[String]) -> Result<IndexMap<String, Package>> { bail!("alpm backend not implemented yet"); }
    fn preview_remove(&self, _flags: &RemoveFlags, _targets: &BTreeSet<String>) -> Result<Vec<String>> { bail!("alpm backend not implemented yet"); }
    fn run_remove(&self, _flags: &RemoveFlags, _targets: &BTreeSet<String>) -> Result<i32> { bail!("alpm backend not implemented yet"); }
}
