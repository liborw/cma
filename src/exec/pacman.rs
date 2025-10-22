use anyhow::{anyhow, Context, Result};
use regex::Regex;
use std::collections::BTreeSet;
use std::process::{Command, Stdio};
use std::io::{self, Read};

use crate::model::{InstallReason, OptionalDep, Package, RemoveFlags, parse_installed_size, strip_version};
use indexmap::IndexMap;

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

/// Query detailed information for a list of packages (chunked to avoid long commandlines).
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
    names.iter().map(|s| format!("'{}'", s.replace("'", r"'\''"))).collect::<Vec<_>>().join(" ")
}

/// Parse output of `pacman -Qi <...>` into Package structs.
fn parse_pacman_qi(text: &str) -> Vec<Package> {
    let mut pkgs = Vec::new();
    let mut cur: Option<Package> = None;
    let mut in_optdeps = false;

    let re_field = Regex::new(r"^([A-Za-z ]+)\s*:\s*(.*)$").unwrap();

    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if let Some(p) = cur.take() {
                pkgs.push(p);
            }
            in_optdeps = false;
            continue;
        }
        if let Some(cap) = re_field.captures(line) {
            let key = cap.get(1).unwrap().as_str().trim().to_string();
            let val = cap.get(2).unwrap().as_str().to_string();

            match key.as_str() {
                "Name" => {
                    if let Some(p) = cur.take() {
                        pkgs.push(p);
                    }
                    cur = Some(Package {
                        name: val.trim().to_string(),
                        version: String::new(),
                        description: String::new(),
                        groups: vec![],
                        install_reason: InstallReason::Unknown,
                        installed_size_bytes: 0,
                        depends: vec![],
                        required_by: vec![],
                        optional_deps: vec![],
                    });
                    in_optdeps = false;
                }
                "Version" => if let Some(p) = cur.as_mut() { p.version = val.trim().to_string(); },
                "Description" => if let Some(p) = cur.as_mut() { p.description = val.trim().to_string(); },
                "Groups" => if let Some(p) = cur.as_mut() {
                    let v = val.trim();
                    if v != "None" && !v.is_empty() {
                        p.groups = v.split_whitespace().map(|s| s.to_string()).collect();
                    }
                },
                "Install Reason" => if let Some(p) = cur.as_mut() {
                    let lower = val.to_lowercase();
                    if lower.contains("explicit") {
                        p.install_reason = InstallReason::Explicit;
                    } else if lower.contains("dependency") {
                        p.install_reason = InstallReason::Dependency;
                    } else {
                        p.install_reason = InstallReason::Unknown;
                    }
                },
                "Installed Size" => if let Some(p) = cur.as_mut() {
                    p.installed_size_bytes = parse_installed_size(val.trim());
                },
                "Depends On" => if let Some(p) = cur.as_mut() {
                    let v = val.trim();
                    if v != "None" && !v.is_empty() {
                        p.depends = v.split_whitespace().map(strip_version).collect();
                    }
                },
                "Required By" => if let Some(p) = cur.as_mut() {
                    let v = val.trim();
                    if v != "None" && !v.is_empty() {
                        p.required_by = v.split_whitespace().map(|s| s.to_string()).collect();
                    }
                },
                "Optional Deps" => {
                    in_optdeps = true;
                    // May be "None" or first item.
                    if let Some(p) = cur.as_mut() {
                        let v = val.trim();
                        if v != "None" && !v.is_empty() {
                            if let Some((name, desc)) = v.split_once(':') {
                                p.optional_deps.push(OptionalDep {
                                    name: strip_version(name),
                                    desc: desc.trim().to_string(),
                                });
                            }
                        }
                    }
                }
                _ => {
                    // Continuations: only Optional Deps presents continuation lines (indented)
                    if in_optdeps {
                        if let Some(p) = cur.as_mut() {
                            let line = line.trim();
                            if !line.is_empty() {
                                if let Some((name, desc)) = line.split_once(':') {
                                    p.optional_deps.push(OptionalDep {
                                        name: strip_version(name),
                                        desc: desc.trim().to_string(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        } else {
            // Probably a continuation of Optional Deps (indented)
            if in_optdeps {
                if let Some(p) = cur.as_mut() {
                    let line = line.trim();
                    if !line.is_empty() {
                        if let Some((name, desc)) = line.split_once(':') {
                            p.optional_deps.push(OptionalDep {
                                name: strip_version(name),
                                desc: desc.trim().to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    pkgs
}

/// Preview what pacman would remove for the current flags/targets.
pub fn preview_remove(flags: &RemoveFlags, targets: &BTreeSet<String>) -> Result<Vec<String>> {
    if targets.is_empty() {
        return Ok(vec![]);
    }
    let args = {
        let mut v = vec!["pacman", "-R", "--print", "--print-format", "%n"];
        v.extend(flags.as_preview_args());
        for t in targets {
            v.push(t);
        }
        v.join(" ")
    };
    let out = Command::new("bash")
        .arg("-lc")
        .arg(args)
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

/// Execute removal by spawning pacman; CMA temporarily disables raw mode and inherits stdio.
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
    // Let user escalate inside their shell (sudo) — we use bash -lc to allow aliases/functions.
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
