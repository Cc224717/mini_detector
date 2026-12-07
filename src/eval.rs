use std::collections::HashMap;

use serde::{Deserialize, Serialize};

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

/// Blind TRE/MEM evaluation for the bindgen-first closed loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindTreMemEval {
    pub protocol: String,
    pub cases_total: usize,
    pub labelled_cases: usize,
    pub tre_labelled: usize,
    pub tre_predicted: usize,
    pub tre_correct: usize,
    pub tre_recall: f64,
    pub tre_precision: f64,
    pub mem_labelled: usize,
    pub mem_predicted: usize,
    pub mem_correct: usize,
    pub mem_recall: f64,
    pub mem_precision: f64,
    pub strong_predicted: usize,
    pub strong_correct: usize,
    pub strong_precision: f64,
    pub pass_with_strong: usize,
}

fn predicts(result: &CaseResult, prefix: &str) -> bool {
    result.findings.iter().any(|f| f.signal.starts_with(prefix))
}

fn has_token(cause: &str, token: &str) -> bool {
    label_tokens(cause).iter().any(|t| t == token)
}

pub fn evaluate_blind_tre_mem(results: &[CaseResult]) -> BlindTreMemEval {
    let mut tre_labelled = 0usize;
    let mut tre_predicted = 0usize;
    let mut tre_correct = 0usize;
    let mut mem_labelled = 0usize;
    let mut mem_predicted = 0usize;
    let mut mem_correct = 0usize;
    let mut strong_predicted = 0usize;
    let mut strong_correct = 0usize;
    let mut labelled_cases = 0usize;
    let mut pass_with_strong = 0usize;

    for r in results {
        let labelled = !r.label_cause_high.trim().is_empty();
        if labelled {
            labelled_cases += 1;
        }

        let pred_tre = predicts(r, "tre.");
        let pred_mem = predicts(r, "mem.");
        let pred_strong = pred_tre || pred_mem;

        if pred_tre {
            tre_predicted += 1;
        }
        if pred_mem {
            mem_predicted += 1;
        }
        if pred_strong {
            strong_predicted += 1;
            if r.is_pass {
                pass_with_strong += 1;
            }
        }

        if has_token(&r.label_cause_high, "TRE") {
            tre_labelled += 1;
            if pred_tre {
                tre_correct += 1;
            }
        }
        if has_token(&r.label_cause_high, "MEM") {
            mem_labelled += 1;
            if pred_mem {
                mem_correct += 1;
            }
        }

        // Strong correctness: predicted class intersects true TRE/MEM tokens.
        if pred_strong && labelled {
            let ok = (pred_tre && has_token(&r.label_cause_high, "TRE"))
                || (pred_mem && has_token(&r.label_cause_high, "MEM"));
            if ok {
                strong_correct += 1;
            }
        }
    }

    let ratio = |num: usize, den: usize| -> f64 {
        if den == 0 {
            0.0
        } else {
            num as f64 / den as f64
        }
    };

    BlindTreMemEval {
        protocol: "blind: detect with tre+layout only, compare Cause labels afterward".into(),
        cases_total: results.len(),
        labelled_cases,
        tre_labelled,
        tre_predicted,
        tre_correct,
        tre_recall: ratio(tre_correct, tre_labelled),
        tre_precision: ratio(tre_correct, tre_predicted),
        mem_labelled,
        mem_predicted,
        mem_correct,
        mem_recall: ratio(mem_correct, mem_labelled),
        mem_precision: ratio(mem_correct, mem_predicted),
        strong_predicted,
        strong_correct,
        strong_precision: ratio(strong_correct, strong_predicted),
        pass_with_strong,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubCauseCoverage {
    pub sub_cause: String,
    pub labelled_cases: usize,
    pub predicted_cases: usize,
    pub correct_cases: usize,
    pub recall: f64,
    pub precision: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindSubCauseEval {
    pub protocol: String,
    pub implemented_sub_causes: Vec<String>,
    pub cases_total: usize,
    pub by_sub_cause: Vec<SubCauseCoverage>,
    pub micro_correct: usize,
    pub micro_predicted: usize,
    pub micro_labelled: usize,
    pub micro_precision: f64,
    pub micro_recall: f64,
}

pub fn evaluate_blind_sub_causes(results: &[CaseResult]) -> BlindSubCauseEval {
    use crate::taxonomy::{split_sub_causes, IMPLEMENTED_SUB_CAUSES};

    let ratio = |num: usize, den: usize| -> f64 {
        if den == 0 {
            0.0
        } else {
            num as f64 / den as f64
        }
    };

    let mut by = Vec::new();
    let mut micro_correct = 0usize;
    let mut micro_predicted = 0usize;
    let mut micro_labelled = 0usize;

    for &name in IMPLEMENTED_SUB_CAUSES {
        let mut labelled = 0usize;
        let mut predicted = 0usize;
        let mut correct = 0usize;
        for r in results {
            let truth = split_sub_causes(&r.label_cause_sub);
            let has_label = truth.iter().any(|t| t == name);
            let has_pred = r.predicted_sub_causes.iter().any(|t| t == name);
            if has_label {
                labelled += 1;
                micro_labelled += 1;
            }
            if has_pred {
                predicted += 1;
                micro_predicted += 1;
            }
            if has_label && has_pred {
                correct += 1;
                micro_correct += 1;
            }
        }
        by.push(SubCauseCoverage {
            sub_cause: name.to_string(),
            labelled_cases: labelled,
            predicted_cases: predicted,
            correct_cases: correct,
            recall: ratio(correct, labelled),
            precision: ratio(correct, predicted),
        });
    }

    BlindSubCauseEval {
        protocol: "blind: predict sub_cause_hint without reading Cause labels; compare afterward"
            .into(),
        implemented_sub_causes: IMPLEMENTED_SUB_CAUSES
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        cases_total: results.len(),
        by_sub_cause: by,
        micro_correct,
        micro_predicted,
        micro_labelled,
        micro_precision: ratio(micro_correct, micro_predicted),
        micro_recall: ratio(micro_correct, micro_labelled),
    }
}
