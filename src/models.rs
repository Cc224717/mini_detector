use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde::Serialize;

#[derive(Debug, Clone)]
pub struct Case {
    pub tool: String,
    pub case_id: String,
    pub path: String,
    pub is_pass: bool,
    pub files: HashMap<String, String>,
    pub title: String,
    pub cause_high: String,
    pub cause_sub: String,
    pub symptom: String,
    pub status: String,
    pub issue_link: String,
}

impl Case {
    pub fn read_text(&self, names: &[&str]) -> String {
        for name in names {
            if let Some(path) = self.files.get(*name) {
                if let Ok(text) = fs::read_to_string(path) {
                    return text;
                }
            }
        }
        String::new()
    }

    /// Prefer a *useful* live reproduce log, otherwise offline; merge when both help.
    pub fn read_error_log(&self) -> String {
        let offline = self.read_text(&[
            "error_message.txt",
            "reported_error.txt",
            "stderr.txt",
            "error.log",
        ]);

        let mut live = String::new();
        if let Some(path) = self.files.get("error_message.live.txt") {
            if let Ok(text) = fs::read_to_string(path) {
                live = text;
            }
        }
        if live.trim().is_empty() {
            let live_fallback = Path::new(&self.path).join("error_message.live.txt");
            if let Ok(text) = fs::read_to_string(&live_fallback) {
                live = text;
            }
        }

        let live_useful = live_log_useful(&live);
        match (live_useful, !offline.trim().is_empty()) {
            (true, true) => format!("{live}\n--- offline error_message.txt ---\n{offline}"),
            (true, false) => live,
            (false, _) => offline,
        }
    }

    pub fn read_generated_rs(&self) -> String {
        // bindgen + occasional cxx/cbindgen rust/C++ bridge outputs
        self.read_text(&[
            "generated_bindings.rs",
            "test.rs.cc",
            "test.rs.h",
            "main.rs.h",
        ])
    }

    /// Rust/C++ bridge or tool input sources beyond classic input.h.
    pub fn read_input_sources(&self) -> String {
        let mut parts = Vec::new();
        for name in [
            "input.h",
            "input.hpp",
            "input",
            "input.m",
            "input.rs",
            "main.rs",
            "lib.rs",
            "test.rs",
            "test.h",
            "test.hpp",
            "test.cc",
        ] {
            let t = self.read_text(&[name]);
            if !t.trim().is_empty() {
                parts.push(t);
            }
        }
        parts.join("\n")
    }

    #[allow(dead_code)]
    pub fn has_any(&self, names: &[&str]) -> bool {
        names.iter().any(|n| self.files.contains_key(*n))
    }

    #[allow(dead_code)]
    pub fn dir(&self) -> &Path {
        Path::new(&self.path)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub checker: String,
    pub signal: String,
    pub severity: String,
    pub summary: String,
    pub evidence: String,
    pub taxonomy_hint: String,
    /// Canonical fine-grained cause, e.g. "Size Mismatch".
    pub sub_cause_hint: String,
}

impl Finding {
    pub fn new(
        checker: &str,
        signal: &str,
        severity: &str,
        summary: &str,
        evidence: impl Into<String>,
        taxonomy_hint: &str,
    ) -> Self {
        Self::with_sub(
            checker,
            signal,
            severity,
            summary,
            evidence,
            taxonomy_hint,
            "",
        )
    }

    pub fn with_sub(
        checker: &str,
        signal: &str,
        severity: &str,
        summary: &str,
        evidence: impl Into<String>,
        taxonomy_hint: &str,
        sub_cause_hint: &str,
    ) -> Self {
        Self {
            checker: checker.to_string(),
            signal: signal.to_string(),
            severity: severity.to_string(),
            summary: summary.to_string(),
            evidence: evidence.into(),
            taxonomy_hint: taxonomy_hint.to_string(),
            sub_cause_hint: sub_cause_hint.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseResult {
    pub tool: String,
    pub case_id: String,
    pub path: String,
    pub is_pass: bool,
    pub detected: bool,
    pub label_cause_high: String,
    pub label_cause_sub: String,
    pub label_symptom: String,
    pub matched_taxonomy: Vec<String>,
    pub matched_sub_causes: Vec<String>,
    pub predicted_sub_causes: Vec<String>,
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub mode: String,
    pub cases_total: usize,
    pub cases_with_findings: usize,
    pub checkers_run: Vec<String>,
    pub by_signal: HashMap<String, usize>,
    pub eval: Option<serde_json::Value>,
    pub results: Vec<CaseResult>,
}

fn live_log_useful(live: &str) -> bool {
    let t = live.trim();
    if t.len() < 80 {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    // Shell plumbing noise without tool output — treat as not useful.
    let noise_only = (lower.contains("command not found")
        || lower.contains("os error")
        || lower.contains("$'\\r'")
        || lower.contains("no such file"))
        && !(lower.contains("error[e")
            || lower.contains("panic")
            || lower.contains("pub ")
            || lower.contains("warning:")
            || lower.contains("bindgen") && t.len() > 200);
    if noise_only {
        return false;
    }
    lower.contains("error")
        || lower.contains("panic")
        || lower.contains("warning")
        || lower.contains("pub ")
        || lower.contains("failed")
        || t.len() >= 200
}
