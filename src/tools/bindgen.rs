//! Bindgen adapter: run IT1 `reproduce.sh` when bash/WSL + bindgen CLI exist.

use super::live_util;
use super::{LiveOutcome, ToolAdapter};
use crate::models::Case;

pub struct BindgenAdapter;

impl ToolAdapter for BindgenAdapter {
    fn name(&self) -> &'static str {
        "bindgen"
    }

    fn live_reproduce(&self, case: &Case, timeout_sec: u64) -> LiveOutcome {
        live_util::live_from_reproduce_sh(case, timeout_sec, "bindgen")
    }
}
