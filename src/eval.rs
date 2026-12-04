use std::collections::HashMap;

use serde::Serialize;

use crate::models::CaseResult;

const LABEL_SIGNAL_PREFIXES: &[(&str, &[&str])] = &[
    ("TRE", &["tre."]),
    ("MEM", &["mem."]),
    ("IDRE", &["compile.", "idre."]),
    ("INC", &["compile.", "incomplete.", "diff."]),
    ("UFC", &["diff.", "ufc_"]),
    ("DTE", &["compile."]),
];

#[derive(Debug, Clone, Serialize)]
pub struct LabelCoverage {
    pub label: String,
    pub labelled_cases: usize,
    pub detected_cases: usize,
    pub recall_approx: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvalSummary {
    pub by_label: HashMap<String, LabelCoverage>,
    pub pass_cases: usize,
    pub pass_with_high: usize,
    pub labelled_cases: usize,
    pub labelled_with_any_finding: usize,
}

fn label_tokens(cause_high: &str) -> Vec<String> {
    cause_high
        .replace(';', ",")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn hits_label(result: &CaseResult, label: &str) -> bool {
    let Some((_, prefixes)) = LABEL_SIGNAL_PREFIXES.iter().find(|(l, _)| *l == label) else {
        return false;
    };
    result
        .findings
        .iter()
        .any(|f| prefixes.iter().any(|p| f.signal.starts_with(p)))
}

pub fn evaluate(results: &[CaseResult]) -> EvalSummary {
    let mut by_label = HashMap::new();
    for (label, _) in LABEL_SIGNAL_PREFIXES {
        by_label.insert(
            (*label).to_string(),
            LabelCoverage {
                label: (*label).to_string(),
                labelled_cases: 0,
                detected_cases: 0,
                recall_approx: 0.0,
            },
        );
    }

    let mut summary = EvalSummary {
        by_label,
        pass_cases: 0,
        pass_with_high: 0,
        labelled_cases: 0,
        labelled_with_any_finding: 0,
    };

    for r in results {
        if r.is_pass {
            summary.pass_cases += 1;
            if r.findings.iter().any(|f| f.severity == "high") {
                summary.pass_with_high += 1;
            }
        }

        let tokens = label_tokens(&r.label_cause_high);
        if tokens.is_empty() {
            continue;
        }
        summary.labelled_cases += 1;
        if r.detected {
            summary.labelled_with_any_finding += 1;
        }

        for token in tokens {
            if let Some(cov) = summary.by_label.get_mut(&token) {
                cov.labelled_cases += 1;
                if hits_label(r, &token) {
                    cov.detected_cases += 1;
                }
            }
        }
    }

    for cov in summary.by_label.values_mut() {
        cov.recall_approx = if cov.labelled_cases == 0 {
            0.0
        } else {
            cov.detected_cases as f64 / cov.labelled_cases as f64
        };
    }

    summary
}
