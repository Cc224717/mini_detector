pub mod compile_fail;
pub mod cpi;
pub mod dte;
pub mod extra;
pub mod idre;
pub mod incomplete;
pub mod layout;
pub mod misc;
pub mod output_diff;
pub mod tbe;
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
    "incomplete",
    "dte",
    "ufc_signature",
    "tbe",
    "cpi",
    "misc",
    "extra",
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
        "incomplete" => Some(Box::new(incomplete::IncompleteChecker)),
        "dte" => Some(Box::new(dte::DteChecker)),
        "ufc_signature" => Some(Box::new(ufc_signature::UfcSignatureChecker)),
        "tbe" => Some(Box::new(tbe::TbeChecker)),
        "cpi" => Some(Box::new(cpi::CpiChecker)),
        "misc" => Some(Box::new(misc::MiscChecker)),
        "extra" => Some(Box::new(extra::ExtraChecker)),
        _ => None,
    }
}

pub fn build_checkers(cfg: &Config, only: Option<&[String]>) -> Vec<Box<dyn Checker>> {
    let mut out = Vec::new();
    for name in ALL_NAMES {
        let selected = match only {
            // Explicit `--checkers` list overrides config enable bits.
            Some(wanted) => wanted.iter().any(|w| w == name),
            None => cfg.checkers.get(*name).copied().unwrap_or(false),
        };
        if !selected {
            continue;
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
