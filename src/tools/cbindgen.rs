//! Cbindgen adapter stub — shared engine only for now.

use super::{LiveOutcome, ToolAdapter};
use crate::models::Case;

pub struct CbindgenAdapter;

impl ToolAdapter for CbindgenAdapter {
    fn name(&self) -> &'static str {
        "cbindgen"
    }

    fn live_reproduce(&self, _case: &Case, _timeout_sec: u64) -> LiveOutcome {
        LiveOutcome {
            ran: false,
            note: "cbindgen adapter stub (use bindgen eval path first)".into(),
            live_log_path: None,
        }
    }
}
