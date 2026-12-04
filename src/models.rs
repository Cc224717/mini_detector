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

    /// Prefer live reproduce log, then dataset offline log.
    pub fn read_error_log(&self) -> String {
        // Live path may be registered after adapter run.
        if let Some(path) = self.files.get("error_message.live.txt") {
            if let Ok(text) = fs::read_to_string(path) {
                if !text.trim().is_empty() {
                    return text;
                }
            }
        }
        let live_fallback = Path::new(&self.path).join("error_message.live.txt");
        if let Ok(text) = fs::read_to_string(&live_fallback) {
            if !text.trim().is_empty() {
                return text;
            }
        }
        self.read_text(&["error_message.txt"])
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
        Self {
            checker: checker.to_string(),
            signal: signal.to_string(),
            severity: severity.to_string(),
            summary: summary.to_string(),
            evidence: evidence.into(),
            taxonomy_hint: taxonomy_hint.to_string(),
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
