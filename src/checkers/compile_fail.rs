use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct CompileFailChecker;

impl Checker for CompileFailChecker {
    fn name(&self) -> &'static str {
        "compile"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let text = case.read_text(&["error_message.txt"]);
        if text.trim().is_empty() {
            return Vec::new();
        }

        let lower = text.to_lowercase();
        let tool_panic_only = lower.contains("panicked at")
            && !text.contains("error[E")
            && !lower.contains("could not compile");
        if tool_panic_only {
            return Vec::new();
        }

        let patterns: [(&str, Regex, &str, &str); 3] = [
            (
                "compile.error_code",
                Regex::new(r"\berror\[E\d{4}\]").unwrap(),
                "mid",
                "Rust compiler error code present",
            ),
            (
                "compile.error_line",
                Regex::new(r"(?m)^error: ").unwrap(),
                "mid",
                "Compiler 'error:' line present",
            ),
            (
                "compile.cargo_failed",
                Regex::new(r"(?i)(could not compile|cargo.+failed|error: could not compile)")
                    .unwrap(),
                "mid",
                "Cargo build failure evidence",
            ),
        ];

        for (signal, re, severity, summary) in patterns {
            if let Some(m) = re.find(&text) {
                let line = first_matching_line(&text, |ln| re.is_match(ln));
                let evidence = if line.is_empty() {
                    m.as_str()
                } else {
                    line
                };
                return vec![Finding::new(
                    self.name(),
                    signal,
                    severity,
                    summary,
                    evidence.chars().take(240).collect::<String>(),
                    "SYMPTOM:Compilation Error",
                )];
            }
        }
        Vec::new()
    }
}
