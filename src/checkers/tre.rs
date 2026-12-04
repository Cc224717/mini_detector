use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct TreChecker;

impl Checker for TreChecker {
    fn name(&self) -> &'static str {
        "tre"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let text = case.read_text(&["error_message.txt"]);
        if text.trim().is_empty() {
            return Vec::new();
        }

        let panic_re = Regex::new(
            r"(?i)(thread '.+' panicked|panicked at|assertion failed|RUST_BACKTRACE)",
        )
        .unwrap();
        let segv_re =
            Regex::new(r"(?i)(SIGSEGV|segmentation fault|signal:\s*11|invalid memory reference)")
                .unwrap();
        let layout_test = Regex::new(r"bindgen_test_layout_|Size of:|Calculated wrong layout")
            .unwrap();

        let mut findings = Vec::new();
        let layout_test_panic = layout_test.is_match(&text);

        if panic_re.is_match(&text) && !layout_test_panic {
            let line = first_matching_line(&text, |ln| panic_re.is_match(ln));
            findings.push(Finding::new(
                self.name(),
                "tre.panic",
                "high",
                "Found panic / assertion failure evidence",
                truncate(line, 240),
                "TRE",
            ));
        }
        if segv_re.is_match(&text) {
            let line = first_matching_line(&text, |ln| segv_re.is_match(ln));
            findings.push(Finding::new(
                self.name(),
                "tre.segfault",
                "high",
                "Found segfault / SIGSEGV evidence",
                truncate(line, 240),
                "TRE",
            ));
        }
        findings
    }
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
