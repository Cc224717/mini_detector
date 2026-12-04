//! CXX adapter stub — shared engine only for now.

use super::{LiveOutcome, ToolAdapter};
use crate::models::Case;

pub struct CxxAdapter;

impl ToolAdapter for CxxAdapter {
    fn name(&self) -> &'static str {
        "cxx"
    }

    fn live_reproduce(&self, _case: &Case, _timeout_sec: u64) -> LiveOutcome {
        LiveOutcome {
            ran: false,
            note: "cxx adapter stub (use bindgen eval path first)".into(),
            live_log_path: None,
        }
    }
}
