pub mod compile_fail;
pub mod incomplete;
pub mod idre;
pub mod layout;
pub mod output_diff;
pub mod tre;
pub mod ufc_signature;

use crate::config::Config;
use crate::models::{Case, Finding};

/// Pluggable checker interface (Clang Analyzer / Rudra style).
pub trait Checker: Send + Sync {
    fn name(&self) -> &'static str;
    fn check(&self, case: &Case) -> Vec<Finding>;
}

const ALL_NAMES: &[&str] = &[
    "tre",
    "compile",
    "layout",
    "diff",
    "idre",
    "ufc_signature",
    "incomplete",
];

pub fn list_checker_names() -> Vec<&'static str> {
    ALL_NAMES.to_vec()
}

fn make_checker(name: &str) -> Option<Box<dyn Checker>> {
    match name {
        "tre" => Some(Box::new(tre::TreChecker)),
        "compile" => Some(Box::new(compile_fail::CompileFailChecker)),
        "layout" => Some(Box::new(layout::LayoutChecker)),
        "diff" => Some(Box::new(output_diff::OutputDiffChecker)),
        "idre" => Some(Box::new(idre::IdreChecker)),
        "ufc_signature" => Some(Box::new(ufc_signature::UfcSignatureChecker)),
        "incomplete" => Some(Box::new(incomplete::IncompleteChecker)),
        _ => None,
    }
}

pub fn build_checkers(cfg: &Config, only: Option<&[String]>) -> Vec<Box<dyn Checker>> {
    let mut out = Vec::new();
    for name in ALL_NAMES {
        let enabled = cfg.checkers.get(*name).copied().unwrap_or(false);
        if !enabled {
            continue;
        }
        if let Some(wanted) = only {
            if !wanted.iter().any(|w| w == name) {
                continue;
            }
        }
        if let Some(c) = make_checker(name) {
            out.push(c);
        }
    }
    out
}

pub fn first_matching_line<'a>(text: &'a str, pred: impl Fn(&str) -> bool) -> &'a str {
    text.lines().find(|ln| pred(ln)).unwrap_or("")
}
