use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::Regex;
use walkdir::WalkDir;

use crate::models::Case;

const TOOLS: &[&str] = &["bindgen", "cbindgen", "cxx"];

const INTERESTING: &[&str] = &[
    "reproduce.sh",
    "error_message.txt",
    "input.h",
    "input.hpp",
    "input.rs",
    "input.m",
    "input",
    "generated_bindings.rs",
    "generated_binding.h",
    "generated_binding.hpp",
    "reported_bindings.rs",
    "reported_bindings.h",
    "reported_binding.h",
    "cbindgen.toml",
    // cxx bridge / shim style fixtures
    "main.rs",
    "lib.rs",
    "test.rs",
    "test.rs.cc",
    "test.rs.h",
    "test.h",
    "test.hpp",
    "test.cc",
    "build.rs",
    "Cargo.toml",
];

pub fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

pub fn default_testcase_root() -> PathBuf {
    workspace_root()
        .join("paper_resources")
        .join("IT1")
        .join("testcases")
}

fn parse_folder_name(name: &str) -> (String, bool) {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^(.+?)\(Pass\)$").unwrap());
    if let Some(caps) = re.captures(name) {
        (caps[1].to_string(), true)
    } else {
        (name.to_string(), false)
    }
}

fn interesting_name(name: &str) -> bool {
    INTERESTING.contains(&name)
        || name.ends_with(".h")
        || name.ends_with(".hpp")
        || name.ends_with(".rs")
        || name.ends_with(".txt")
        || name.ends_with(".sh")
        || name.ends_with(".toml")
}

fn collect_files(case_dir: &Path) -> HashMap<String, String> {
    let mut files = HashMap::new();
    for entry in WalkDir::new(case_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        let path = entry.path();
        // Skip cargo target directories.
        if path.components().any(|c| c.as_os_str() == "target") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !interesting_name(name) {
            continue;
        }
        let parent_is_case = path.parent() == Some(case_dir);
        if parent_is_case || !files.contains_key(name) {
            files.insert(name.to_string(), path.display().to_string());
        }
    }
    files
}

pub fn discover_cases(
    testcase_root: Option<&Path>,
    tools: Option<&[String]>,
    ids: Option<&[String]>,
    limit: Option<usize>,
) -> Vec<Case> {
    let root = testcase_root
        .map(Path::to_path_buf)
        .unwrap_or_else(default_testcase_root);
    let wanted_tools: Vec<String> = tools
        .map(|t| t.to_vec())
        .unwrap_or_else(|| TOOLS.iter().map(|s| (*s).to_string()).collect());
    let id_set: Option<HashSet<&str>> =
        ids.map(|v| v.iter().map(String::as_str).collect::<HashSet<_>>());

    let mut cases = Vec::new();
    for tool in wanted_tools {
        let tool_dir = root.join(&tool);
        if !tool_dir.is_dir() {
            continue;
        }
        let mut children: Vec<_> = std::fs::read_dir(&tool_dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        children.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        for child in children {
            let folder = child
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let (case_id, is_pass) = parse_folder_name(&folder);
            if let Some(set) = &id_set {
                if !set.contains(case_id.as_str()) && !set.contains(folder.as_str()) {
                    continue;
                }
            }
            cases.push(Case {
                tool: tool.clone(),
                case_id,
                path: child.display().to_string(),
                is_pass,
                files: collect_files(&child),
                title: String::new(),
                cause_high: String::new(),
                cause_sub: String::new(),
                symptom: String::new(),
                status: String::new(),
                issue_link: String::new(),
            });
            if let Some(lim) = limit {
                if cases.len() >= lim {
                    return cases;
                }
            }
        }
    }
    cases
}
