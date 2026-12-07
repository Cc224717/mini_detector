//! Cbindgen adapter: run IT1 `reproduce.sh` when bash/WSL + cbindgen CLI exist.

use super::live_util;
use super::{LiveOutcome, ToolAdapter};
use crate::models::Case;

pub struct CbindgenAdapter;

impl ToolAdapter for CbindgenAdapter {
    fn name(&self) -> &'static str {
        "cbindgen"
    }

    fn live_reproduce(&self, case: &Case, timeout_sec: u64) -> LiveOutcome {
        live_util::live_from_reproduce_sh(case, timeout_sec, "cbindgen")
    }
}
