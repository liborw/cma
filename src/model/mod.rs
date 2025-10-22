use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum InstallReason {
    Explicit,
    Dependency,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptionalDep {
    pub name: String,
    pub desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Package {
    pub name: String,
    pub version: String,
    pub description: String,
    pub groups: Vec<String>,
    pub install_reason: InstallReason,
    pub installed_size_bytes: u64,
    pub depends: Vec<String>,
    pub required_by: Vec<String>,
    pub optional_deps: Vec<OptionalDep>,
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct RemoveFlags {
    pub recursive: bool,     // -s
    pub recurse_all: bool,   // -ss
    pub cascade: bool,       // -c
    pub unneeded: bool,      // -u
    pub nosave: bool,        // -n
}

impl RemoveFlags {
    pub fn as_preview_args(&self) -> Vec<&'static str> {
        let mut v = vec![];
        if self.cascade { v.push("-c"); }
        if self.recursive {
            if self.recurse_all { v.push("-ss"); } else { v.push("-s"); }
        }
        if self.unneeded { v.push("-u"); }
        v
    }
    pub fn as_run_args(&self) -> Vec<&'static str> {
        let mut v = self.as_preview_args();
        if self.nosave { v.push("-n"); }
        v
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoveReason {
    Target,
    AutoDep { parents: Vec<String> },
    ExplicitDep, // requires -ss
    Cascade { because_of: Vec<String> },
    Unneeded,
    Blocked { required_by: Vec<String> },
}

pub fn parse_installed_size(s: &str) -> u64 {
    let re = Regex::new(r"(?i)^\s*([\d\.]+)\s*(b|kb|kib|mb|mib|gb|gib)?\s*$").unwrap();
    let s = s.trim();
    let caps = match re.captures(s) {
        Some(c) => c,
        None => return 0,
    };
    let val: f64 = caps.get(1).unwrap().as_str().parse().unwrap_or(0.0);
    let unit = caps.get(2).map(|m| m.as_str().to_lowercase()).unwrap_or_else(|| "b".to_string());
    let mult = match unit.as_str() {
        "b" => 1.0,
        "kb" | "kib" => 1024.0,
        "mb" | "mib" => 1024.0 * 1024.0,
        "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    (val * mult) as u64
}

pub fn strip_version(token: &str) -> String {
    let token = token.split(':').next().unwrap_or(token);
    let re = Regex::new(r"^([A-Za-z0-9@._+\-]+)").unwrap();
    if let Some(c) = re.captures(token.trim()) {
        c.get(1).unwrap().as_str().to_string()
    } else {
        token.trim().to_string()
    }
}

// (A simpler reason engine is implemented in app.rs using local 'required_by' to avoid building a global graph.)
