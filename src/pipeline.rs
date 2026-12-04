use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use crate::checkers::{build_checkers, Checker};
use crate::config::Config;
use crate::discover::discover_cases;
use crate::eval::evaluate;
use crate::labels::{attach_labels, load_labels};
use crate::live::try_live_reproduce;
use crate::models::{CaseResult, Report};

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
}

pub fn run_pipeline(opts: PipelineOpts<'_>) -> Result<Report> {
    let cfg = opts.cfg;
    let mut cases = discover_cases(
        cfg.testcase_root.as_deref(),
        opts.tools,
        opts.ids,
        opts.limit,
    );
    let labels = load_labels(cfg.label_root.as_deref())?;
    attach_labels(&mut cases, &labels);

    let active: Vec<Box<dyn Checker>> = build_checkers(&cfg, opts.checker_names);
    let checker_names: Vec<String> = active.iter().map(|c| c.name().to_string()).collect();

    let mut results = Vec::new();
    let mut signal_counter: HashMap<String, usize> = HashMap::new();

    for case in &cases {
        let mut notes = Vec::new();
        if cfg.live {
            let (ran, note) = try_live_reproduce(case, cfg.live_timeout_sec);
            notes.push(format!("{}{note}", if ran { "live: " } else { "live-skip: " }));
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

        let hints: Vec<String> = findings.iter().map(|f| f.taxonomy_hint.clone()).collect();
        let matched = taxonomy_overlap(&hints, &case.cause_high);
        let detected = !findings.is_empty();

        results.push(CaseResult {
            tool: case.tool.clone(),
            case_id: case.case_id.clone(),
            path: case.path.clone(),
            is_pass: case.is_pass,
            detected,
            label_cause_high: case.cause_high.clone(),
            label_cause_sub: case.cause_sub.clone(),
            label_symptom: case.symptom.clone(),
            matched_taxonomy: matched,
            findings,
            notes,
        });
    }

    let eval = if cfg.eval {
        Some(serde_json::to_value(evaluate(&results))?)
    } else {
        None
    };

    let cases_with_findings = results.iter().filter(|r| r.detected).count();
    Ok(Report {
        mode: if cfg.live {
            "live+offline".into()
        } else {
            "offline".into()
        },
        cases_total: results.len(),
        cases_with_findings,
        checkers_run: checker_names,
        by_signal: signal_counter,
        eval,
        results,
    })
}

pub fn _path_exists(p: Option<&Path>) -> bool {
    p.map(|p| p.exists()).unwrap_or(false)
}
