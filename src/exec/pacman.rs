//! pacman CLI backend: lists packages, fetches details via `-Qi`,
//! previews removals via `-R --print`, and runs removals.

use anyhow::{anyhow, Context, Result};
use indexmap::IndexMap;
use regex::Regex;
use std::collections::BTreeSet;
use std::process::{Command, Stdio};

use crate::model::{InstallReason, Package, RemoveFlags};

/// List installed package names (sorted).
pub fn list_installed() -> Result<Vec<String>> {
    let out = Command::new("bash")
        .arg("-lc")
        .arg("pacman -Qq")
        .output()
        .context("running pacman -Qq")?;
    if !out.status.success() {
        return Err(anyhow!("pacman -Qq failed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let mut names: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    names.sort();
    Ok(names)
}

/// Query details for a list of packages using `pacman -Qi` (chunked).
pub fn query_packages(all_names: &[String]) -> Result<IndexMap<String, Package>> {
    let mut map: IndexMap<String, Package> = IndexMap::new();
    let chunk_size = 200usize;
    for chunk in all_names.chunks(chunk_size) {
        let args = format!("pacman -Qi {}", shell_escape(chunk));
        let out = Command::new("bash")
            .arg("-lc")
            .arg(args)
            .output()
            .context("running pacman -Qi")?;
        if !out.status.success() {
            return Err(anyhow!("pacman -Qi failed: {}", String::from_utf8_lossy(&out.stderr)));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for pkg in parse_pacman_qi(&text) {
            map.insert(pkg.name.clone(), pkg);
        }
    }
    Ok(map)
}

fn shell_escape(names: &[String]) -> String {
    names
        .iter()
        .map(|s| format!("'{}'", s.replace('\'', r"'\''")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse `pacman -Qi` text into `Package` records.
fn parse_pacman_qi(text: &str) -> Vec<Package> {
    let mut pkgs = Vec::new();
    let mut cur: Option<Package> = None;

    let re_field = Regex::new(r"^([A-Za-z ]+)\s*:\s*(.*)$").unwrap();

    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if let Some(p) = cur.take() {
                pkgs.push(p);
            }
            continue;
        }
        if let Some(cap) = re_field.captures(line) {
            let key = cap.get(1).unwrap().as_str().trim();
            let val = cap.get(2).unwrap().as_str().trim();

            match key {
                "Name" => {
                    if let Some(p) = cur.take() {
                        pkgs.push(p);
                    }
                    cur = Some(Package {
                        name: val.to_string(),
                        version: String::new(),
                        description: String::new(),
                        install_reason: InstallReason::Unknown,
                        required_by: vec![],
                        depends: vec![],
                        installed_size_bytes: 0,
                    });
                }
                "Version" => if let Some(p) = cur.as_mut() { p.version = val.to_string(); },
                "Description" => if let Some(p) = cur.as_mut() { p.description = val.to_string(); },
                "Install Reason" => if let Some(p) = cur.as_mut() {
                    let lc = val.to_lowercase();
                    p.install_reason = if lc.contains("explicit") {
                        InstallReason::Explicit
                    } else if lc.contains("dependency") {
                        InstallReason::Dependency
                    } else {
                        InstallReason::Unknown
                    };
                },
                "Depends On" => if let Some(p) = cur.as_mut() {
                    if val != "None" && !val.is_empty() {
                        p.depends = val.split_whitespace().map(strip_version).collect();
                    }
                },
                "Required By" => if let Some(p) = cur.as_mut() {
                    if val != "None" && !val.is_empty() {
                        p.required_by = val.split_whitespace().map(|s| s.to_string()).collect();
                    }
                },
                "Installed Size" => if let Some(p) = cur.as_mut() {
                    p.installed_size_bytes = parse_installed_size(val);
                },
                _ => {}
            }
        }
    }

    pkgs
}

/// Extract the bare package name from a dependency token like `foo>=1.2`.
fn strip_version(token: &str) -> String {
    let token = token.split(':').next().unwrap_or(token);
    let re = Regex::new(r"^([A-Za-z0-9@._+\-]+)").unwrap();
    if let Some(c) = re.captures(token.trim()) {
        c.get(1).unwrap().as_str().to_string()
    } else {
        token.trim().to_string()
    }
}

/// Parse sizes such as "2.3 MiB" / "234 KiB".
fn parse_installed_size(s: &str) -> u64 {
    let re = Regex::new(r"(?i)^\s*([\d\.]+)\s*(b|kb|kib|mb|mib|gb|gib)?\s*$").unwrap();
    if let Some(cap) = re.captures(s.trim()) {
        let val: f64 = cap[1].parse().unwrap_or(0.0);
        let mult = match cap.get(2).map(|m| m.as_str().to_lowercase()).as_deref() {
            Some("kb") | Some("kib") => 1024.0,
            Some("mb") | Some("mib") => 1024.0 * 1024.0,
            Some("gb") | Some("gib") => 1024.0 * 1024.0 * 1024.0,
            _ => 1.0,
        };
        (val * mult) as u64
    } else {
        0
    }
}

/// Preview which packages would be removed (names only) using `pacman -R --print`.
pub fn preview_remove(flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<Vec<String>> {
    if targets.is_empty() {
        return Ok(vec![]);
    }
    let mut args = vec!["pacman", "-R", "--print", "--print-format", "%n"];
    args.extend(flags.as_preview_args());
    for t in targets {
        args.push(t);
    }
    let cmd = args.join(" ");
    let out = Command::new("bash")
        .arg("-lc")
        .arg(cmd)
        .output()
        .context("running pacman -R --print")?;
    if !out.status.success() {
        return Err(anyhow!("preview failed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let names: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Ok(names)
}

/// Run the actual removal (suspends the TUI, inherits stdio so sudo/pacman can prompt).
pub fn run_remove(flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<i32> {
    if targets.is_empty() {
        return Ok(0);
    }
    let mut cmd = String::from("pacman -R");
    for a in flags.as_run_args() {
        cmd.push(' ');
        cmd.push_str(a);
    }
    for t in targets {
        cmd.push(' ');
        cmd.push_str(t);
    }
    let status = Command::new("bash")
        .arg("-lc")
        .arg(cmd)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .context("running pacman -R")?;
    Ok(status.code().unwrap_or(-1))
}
