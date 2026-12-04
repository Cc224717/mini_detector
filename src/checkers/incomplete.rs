//! Incomplete Code (INC) — missing types/functions/attrs. Phase-5 stub.

use super::Checker;
use crate::models::{Case, Finding};

pub struct IncompleteChecker;

impl Checker for IncompleteChecker {
    fn name(&self) -> &'static str {
        "incomplete"
    }

    fn check(&self, _case: &Case) -> Vec<Finding> {
        Vec::new()
    }
}
