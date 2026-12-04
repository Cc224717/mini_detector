use super::Checker;
use crate::models::{Case, Finding};

const GEN: &[&str] = &[
    "generated_bindings.rs",
    "generated_binding.h",
    "generated_binding.hpp",
];
const REP: &[&str] = &[
    "reported_bindings.rs",
    "reported_bindings.h",
    "reported_binding.h",
];

pub struct OutputDiffChecker;

impl Checker for OutputDiffChecker {
    fn name(&self) -> &'static str {
        "diff"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let gen = case.read_text(GEN);
        let rep = case.read_text(REP);
        if gen.trim().is_empty() || rep.trim().is_empty() {
            return Vec::new();
        }

        let gen_lines = normalize(&gen);
        let rep_lines = normalize(&rep);
        if gen_lines == rep_lines {
            return Vec::new();
        }

        let sample_rep: Vec<&str> = rep_lines.iter().take(80).copied().collect();
        let sample_gen: Vec<&str> = gen_lines.iter().take(80).copied().collect();
        let (changed, evidence) = rough_diff(&sample_rep, &sample_gen);
        if changed < 2 {
            return Vec::new();
        }

        vec![Finding::new(
            self.name(),
            "diff.generated_vs_reported",
            "low",
            &format!(
                "generated and reported bindings differ ({changed} line markers in sample)"
            ),
            evidence,
            "UFC/INC?",
        )]
    }
}

fn normalize(text: &str) -> Vec<&str> {
    text.lines()
        .map(|l| l.trim_end())
        .filter(|line| {
            let t = line.trim();
            if t.is_empty() {
                return false;
            }
            if t.starts_with("/* automatically generated") {
                return false;
            }
            true
        })
        .collect()
}

fn rough_diff(reported: &[&str], generated: &[&str]) -> (usize, String) {
    let mut changed = 0usize;
    let mut evidence = String::from("--- reported\n+++ generated\n");
    let max = reported.len().max(generated.len()).min(40);
    for i in 0..max {
        let a = reported.get(i).copied().unwrap_or("");
        let b = generated.get(i).copied().unwrap_or("");
        if a == b {
            continue;
        }
        if !a.is_empty() {
            changed += 1;
            if evidence.lines().count() < 22 {
                evidence.push('-');
                evidence.push_str(a);
                evidence.push('\n');
            }
        }
        if !b.is_empty() {
            changed += 1;
            if evidence.lines().count() < 22 {
                evidence.push('+');
                evidence.push_str(b);
                evidence.push('\n');
            }
        }
    }
    (changed, evidence)
}
