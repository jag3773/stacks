//! The crate graph of the design: dependencies only point down the tiers. Cargo itself refuses a
//! cycle; this refuses an arrow that skips the rules (`logic` on SQLite, a library crate on GPUI).

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use serde_json::Value;

/// This machine's target: its dependencies are on disk already, so the test asks nothing of the network.
fn host() -> String {
    let out = Command::new("rustc").arg("-vV").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().find_map(|l| l.strip_prefix("host: ")).unwrap().to_string()
}

/// Every dependency of each workspace member, followed through the whole tree. Dev-dependencies are
/// left out: a test may borrow a helper from anywhere.
fn reach() -> BTreeMap<String, BTreeSet<String>> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", &host()])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let meta: Value = serde_json::from_slice(&out.stdout).unwrap();
    let names: BTreeMap<&str, &str> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["id"].as_str().unwrap(), p["name"].as_str().unwrap()))
        .collect();
    let mut direct: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().unwrap() {
        let deps = node["deps"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["dep_kinds"].as_array().unwrap().iter().any(|k| k["kind"].as_str() != Some("dev")));
        direct.insert(node["id"].as_str().unwrap(), deps.map(|d| d["pkg"].as_str().unwrap()).collect());
    }
    let members = meta["workspace_members"].as_array().unwrap().iter().map(|m| m.as_str().unwrap());
    members
        .map(|member| {
            let (mut seen, mut todo) = (BTreeSet::new(), direct[member].clone());
            while let Some(id) = todo.pop() {
                if seen.insert(id) {
                    todo.extend(&direct[id]);
                }
            }
            (names[member].to_string(), seen.into_iter().map(|id| names[id].to_string()).collect())
        })
        .collect()
}

#[test]
fn dependencies_only_point_down() {
    let reach = reach();
    // Each crate and what it may never reach, however far down.
    let rules: &[(&str, &[&str])] = &[
        (
            "logic",
            &[
                "gpui", "rusqlite", "ureq", "notify", "store", "platform", "pdf", "query", "library", "sync",
                "replica", "host", "mcp", "stacks",
            ],
        ),
        ("store", &["gpui", "pdf", "query", "library", "sync", "replica", "host", "mcp", "stacks"]),
        (
            "platform",
            &["gpui", "rusqlite", "store", "pdf", "query", "library", "sync", "replica", "host", "mcp", "stacks"],
        ),
        (
            "pdf",
            &["gpui", "rusqlite", "store", "platform", "query", "library", "sync", "replica", "host", "mcp", "stacks"],
        ),
        ("query", &["gpui", "pdf", "library", "sync", "replica", "host", "mcp", "stacks"]),
        ("library", &["gpui", "rusqlite", "store", "platform", "query", "sync", "replica", "host", "mcp", "stacks"]),
        // The phone will have the same engine with other doors: nothing of a computer may be in it.
        (
            "sync",
            &[
                "gpui",
                "rusqlite",
                "ureq",
                "notify",
                "getrandom",
                "store",
                "platform",
                "pdf",
                "query",
                "library",
                "replica",
                "host",
                "mcp",
                "stacks",
            ],
        ),
        ("replica", &["gpui", "pdf", "query", "library", "host", "mcp", "stacks"]),
        ("host", &["gpui", "sync", "replica", "mcp", "stacks"]),
        // It runs on a server with no window.
        ("stacks-sync", &["gpui", "pdf", "query", "library", "host", "mcp", "stacks"]),
        ("mcp", &["gpui", "stacks"]),
    ];
    for (name, banned) in rules {
        // A crate the plan has not built yet has nothing to check.
        let Some(deps) = reach.get(*name) else { continue };
        for b in *banned {
            assert!(!deps.contains(*b), "`{name}` reaches `{b}`");
        }
    }
    for name in [
        "logic",
        "store",
        "platform",
        "pdf",
        "query",
        "library",
        "sync",
        "replica",
        "host",
        "mcp",
        "stacks",
        "stacks-sync",
    ] {
        assert!(reach.contains_key(name), "`{name}` is not in the workspace");
    }
}
