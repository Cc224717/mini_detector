//! Identifier Resolution Error (IDRE) — Phase-5 stub.
//!
//! Later: parse generated bindings with `syn`, flag keywords without `r#`,
//! duplicate definitions, alias cycles, name shadowing.

use super::Checker;
use crate::models::{Case, Finding};

pub struct IdreChecker;

impl Checker for IdreChecker {
    fn name(&self) -> &'static str {
        "idre"
    }

    fn check(&self, _case: &Case) -> Vec<Finding> {
        Vec::new()
    }
}
