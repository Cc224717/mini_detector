use std::collections::HashMap;

use anyhow::Result;

use crate::checkers::{build_checkers, Checker};
use crate::config::Config;
use crate::discover::discover_cases;
use crate::eval::{evaluate, evaluate_blind_tre_mem};
use crate::labels::{attach_labels, load_labels};
use crate::models::{Case, CaseResult, Report};
use crate::tools::adapter_for;

fn taxonomy_overlap(hints: &[String], label_high: &str) -> Vec<String> {
    if label_high.is_empty() {
        return Vec::new();
    }
    let label_parts: Vec<String> = label_high
        .replace(';', ",")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let mut hit = Vec::new();
    for hint in hints {
        for token in hint.replace('?', "").replace('/', ",").split(',') {
            let token = token.trim();
            if token.starts_with("SYMPTOM:") {
                continue;
            }
            if label_parts.iter().any(|p| p == token) && !hit.iter().any(|h| h == token) {
                hit.push(token.to_string());
            }
        }
    }
    hit
}

pub struct PipelineOpts<'a> {
    pub cfg: Config,
    pub tools: Option<&'a [String]>,
    pub ids: Option<&'a [String]>,
    pub limit: Option<usize>,
    pub checker_names: Option<&'a [String]>,
    /// If true: checkers never see Cause labels; labels attached only for scoring.
    pub blind: bool,
    /// If true: attach BlindTreMemEval instead of/in addition to generic eval.
    pub blind_tre_mem_eval: bool,
}

fn strip_labels_for_blind(case: &mut Case) {
    case.title.clear();
    case.cause_high.clear();
    case.cause_sub.clear();
    case.symptom.clear();
    case.status.clear();
    case.issue_link.clear();
}

pub fn run_pipeline(opts: PipelineOpts<'_>) -> Result<Report> {
    let cfg = opts.cfg;
    let mut cases = discover_cases(
        cfg.testcase_root.as_deref(),
        opts.tools,
        opts.ids,
        opts.limit,
    );

    // Always load labels for post-hoc scoring, but optionally hide them during check.
    let labels = load_labels(cfg.label_root.as_deref())?;
    attach_labels(&mut cases, &labels);

    // Snapshot ground truth, then strip if blind.
    let truth: Vec<(String, String, String, String)> = cases
        .iter()
        .map(|c| {
            (
                c.cause_high.clone(),
                c.cause_sub.clone(),
                c.symptom.clone(),
                c.title.clone(),
            )
        })
        .collect();

    if opts.blind {
        for case in &mut cases {
            strip_labels_for_blind(case);
        }
    }

    let active: Vec<Box<dyn Checker>> = build_checkers(&cfg, opts.checker_names);
    let checker_names: Vec<String> = active.iter().map(|c| c.name().to_string()).collect();

    let mut results = Vec::new();
    let mut signal_counter: HashMap<String, usize> = HashMap::new();

    for (idx, case) in cases.iter_mut().enumerate() {
        let mut notes = Vec::new();
        if cfg.live {
            let adapter = adapter_for(&case.tool);
            let outcome = adapter.live_reproduce(case, cfg.live_timeout_sec);
            notes.push(format!(
                "{}{}",
                if outcome.ran { "live: " } else { "live-skip: " },
                outcome.note
            ));
            if let Some(path) = outcome.live_log_path {
                case.files
                    .insert("error_message.live.txt".to_string(), path);
            }
        }

        let mut findings = Vec::new();
        for checker in &active {
            for finding in checker.check(case) {
                if cfg.allows_severity(&finding.severity) {
                    findings.push(finding);
                }
            }
        }

        for f in &findings {
            *signal_counter.entry(f.signal.clone()).or_insert(0) += 1;
        }

        // Restore labels for scoring / report (never used by checkers in blind mode).
        let (cause_high, cause_sub, symptom, _title) = &truth[idx];
        let hints: Vec<String> = findings.iter().map(|f| f.taxonomy_hint.clone()).collect();
        let matched = taxonomy_overlap(&hints, cause_high);
        let detected = !findings.is_empty();

        results.push(CaseResult {
            tool: case.tool.clone(),
            case_id: case.case_id.clone(),
            path: case.path.clone(),
            is_pass: case.is_pass,
            detected,
            label_cause_high: cause_high.clone(),
            label_cause_sub: cause_sub.clone(),
            label_symptom: symptom.clone(),
            matched_taxonomy: matched,
            findings,
            notes,
        });
    }

    let eval = if opts.blind_tre_mem_eval {
        Some(serde_json::to_value(evaluate_blind_tre_mem(&results))?)
    } else if cfg.eval {
        Some(serde_json::to_value(evaluate(&results))?)
    } else {
        None
    };

    let mode = match (opts.blind, cfg.live) {
        (true, true) => "blind+live",
        (true, false) => "blind+offline",
        (false, true) => "live+offline",
        (false, false) => "offline",
    };

    let cases_with_findings = results.iter().filter(|r| r.detected).count();
    Ok(Report {
        mode: mode.into(),
        cases_total: results.len(),
        cases_with_findings,
        checkers_run: checker_names,
        by_signal: signal_counter,
        eval,
        results,
    })
}
