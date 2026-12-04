//! Unfaithful Code — function signature mismatches. Phase-5 stub.

use super::Checker;
use crate::models::{Case, Finding};

pub struct UfcSignatureChecker;

impl Checker for UfcSignatureChecker {
    fn name(&self) -> &'static str {
        "ufc_signature"
    }

    fn check(&self, _case: &Case) -> Vec<Finding> {
        Vec::new()
    }
}
