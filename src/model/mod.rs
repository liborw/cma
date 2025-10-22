use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, VecDeque};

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

impl Package {
    pub fn short_desc(&self) -> String {
        if self.description.is_empty() {
            self.name.clone()
        } else {
            self.description.clone()
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct RemoveFlags {
    pub recursive: bool,     // -s
    pub recurse_all: bool,   // -ss
    pub cascade: bool,       // -c
    pub unneeded: bool,      // -u
    pub nosave: bool,        // -n   (only for actual run; not needed for preview)
}

impl RemoveFlags {
    pub fn as_preview_args(&self) -> Vec<&'static str> {
        // Note: omit -n during preview; it doesn't affect the set and keeps preview error-free.
        let mut v = vec![];
        if self.cascade {
            v.push("-c");
        }
        if self.recursive {
            if self.recurse_all {
                v.push("-ss");
            } else {
                v.push("-s");
            }
        }
        if self.unneeded {
            v.push("-u");
        }
        v
    }
    pub fn as_run_args(&self) -> Vec<&'static str> {
        let mut v = self.as_preview_args();
        if self.nosave {
            v.push("-n");
        }
        v
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoveReason {
    Target,
    AutoDep { parents: Vec<String> },
    ExplicitDep, // requires -ss
    Cascade { because_of: Vec<String> },
    Unneeded,    // target that is unneeded
    Blocked { required_by: Vec<String> }, // not in preview; shown in info panel
}

#[derive(Debug, Default, Clone)]
pub struct Graph {
    /// pkg -> direct dependencies
    pub fwd: HashMap<String, BTreeSet<String>>,
    /// pkg -> direct reverse dependents
    pub rev: HashMap<String, BTreeSet<String>>,
}

impl Graph {
    pub fn from_packages(pkgs: &IndexMap<String, Package>) -> Self {
        let mut g = Graph::default();
        for (name, p) in pkgs.iter() {
            let deps: BTreeSet<String> = p.depends.iter().cloned().collect();
            g.fwd.insert(name.clone(), deps);
        }
        // Build reverse
        for (name, p) in pkgs.iter() {
            for d in &p.depends {
                g.rev.entry(d.clone()).or_default().insert(name.clone());
            }
        }
        g
    }

    pub fn dep_closure(&self, roots: &BTreeSet<String>) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut q: VecDeque<String> = roots.iter().cloned().collect();
        while let Some(n) = q.pop_front() {
            if !seen.insert(n.clone()) { continue; }
            if let Some(children) = self.fwd.get(&n) {
                for c in children {
                    q.push_back(c.clone());
                }
            }
        }
        seen
    }

    pub fn rev_closure(&self, roots: &BTreeSet<String>) -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut q: VecDeque<String> = roots.iter().cloned().collect();
        while let Some(n) = q.pop_front() {
            if !seen.insert(n.clone()) { continue; }
            if let Some(parents) = self.rev.get(&n) {
                for p in parents {
                    q.push_back(p.clone());
                }
            }
        }
        seen
    }
}

pub fn parse_installed_size(s: &str) -> u64 {
    // Formats like: "Installed Size : 2.3 MiB" or "234 KiB"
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

/// Simple helper: extract bare package name from a token like "foo>=1.2" or "bar<2".
pub fn strip_version(token: &str) -> String {
    // Optional Deps lines can be like "foo: description" — strip after ":" as well when needed
    let token = token.split(':').next().unwrap_or(token);
    let re = Regex::new(r"^([A-Za-z0-9@._+\-]+)").unwrap();
    if let Some(c) = re.captures(token.trim()) {
        c.get(1).unwrap().as_str().to_string()
    } else {
        token.trim().to_string()
    }
}

/// Compute a human reason for why `pkg` is (or is not) removed given current flags/selection/preview.
pub fn reason_for(
    pkg: &str,
    flags: &RemoveFlags,
    targets: &BTreeSet<String>,
    removed_set: &BTreeSet<String>,
    graph: &Graph,
    pkgs: &IndexMap<String, Package>,
) -> RemoveReason {
    let all_installed: BTreeSet<String> = pkgs.keys().cloned().collect();
    let kept: BTreeSet<String> = all_installed.difference(removed_set).cloned().collect();

    if targets.contains(pkg) {
        // If -u is set, targets remain only if unneeded; preview already filtered.
        if flags.unneeded {
            // Confirm it's truly unneeded in current graph
            let dependents = graph.rev.get(pkg).cloned().unwrap_or_default();
            let kept_dependents: Vec<String> = dependents.into_iter().filter(|d| kept.contains(d)).collect();
            if kept_dependents.is_empty() {
                return RemoveReason::Unneeded;
            }
        }
        // If blocked (not in removed_set), "blocked" will be shown by caller by checking presence in preview.
        return RemoveReason::Target;
    }

    // Cascade?
    if flags.cascade {
        let parents = graph.rev.get(pkg).cloned().unwrap_or_default();
        // If any parent (dependent) is removed, we classify as cascade.
        let because_of: Vec<String> = parents.into_iter().filter(|p| removed_set.contains(p)).collect();
        if !because_of.is_empty() {
            return RemoveReason::Cascade { because_of };
        }
    }

    // Auto-dep vs explicit-dep under -s / -ss
    if flags.recursive {
        // Determine if pkg is in dep-closure of targets
        // Cheap: check if any removed neighbor depends on pkg; or if any target depends (via fwd closure)
        // We'll do a cheaper heuristic: if all dependents of pkg are removed, it's an auto removal candidate.
        let dependents = graph.rev.get(pkg).cloned().unwrap_or_default();
        let kept_dependents: Vec<String> = dependents.iter().filter(|d| kept.contains(*d)).cloned().collect();
        if kept_dependents.is_empty() {
            // Check explicit vs dep
            let explicit = pkgs.get(pkg).map(|p| p.install_reason == InstallReason::Explicit).unwrap_or(false);
            if explicit && !flags.recurse_all {
                return RemoveReason::ExplicitDep;
            } else {
                // Give a hint of parents (packages that require this one) that are being removed
                let parents: Vec<String> = dependents.into_iter().filter(|d| removed_set.contains(d)).collect();
                return RemoveReason::AutoDep { parents };
            }
        }
    }

    // Fallback
    RemoveReason::Target
}
