//! Data types used by the app and backends.

use serde::{Deserialize, Serialize};

/// Why a package is installed (parsed from `pacman -Qi`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum InstallReason {
    Explicit,
    Dependency,
    Unknown,
}

/// Minimal package model used by the TUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub description: String,
    pub install_reason: InstallReason,
    pub required_by: Vec<String>,
    pub depends: Vec<String>,
    pub installed_size_bytes: u64,
}

/// Removal flags toggled in the UI.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct RemoveFlags {
    pub recursive: bool,   // -s
    pub recurse_all: bool, // -ss (future)
    pub cascade: bool,     // -c
    pub unneeded: bool,    // -u
    pub nosave: bool,      // -n (applied only to the actual run)
}

impl RemoveFlags {
    /// Map flags to args for `pacman -R` preview.
    pub fn as_preview_args(&self) -> Vec<&'static str> {
        let mut v = vec![];
        if self.cascade { v.push("-c"); }
        if self.recursive {
            if self.recurse_all { v.push("-ss"); } else { v.push("-s"); }
        }
        if self.unneeded { v.push("-u"); }
        v
    }
    /// Map flags to args for the real run.
    pub fn as_run_args(&self) -> Vec<&'static str> {
        let mut v = self.as_preview_args();
        if self.nosave { v.push("-n"); }
        v
    }
}
