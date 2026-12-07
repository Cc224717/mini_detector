//! CXX adapter: run IT1 `reproduce.sh` (often `cargo build` / cxxbridge).

use super::live_util;
use super::{LiveOutcome, ToolAdapter};
use crate::models::Case;

pub struct CxxAdapter;

impl ToolAdapter for CxxAdapter {
    fn name(&self) -> &'static str {
        "cxx"
    }

    fn live_reproduce(&self, case: &Case, timeout_sec: u64) -> LiveOutcome {
        // Prefer cxxbridge when present; cargo covers full crate fixtures.
        if case.files.contains_key("reproduce.sh") {
            let script = case.read_text(&["reproduce.sh"]).to_ascii_lowercase();
            let cli = if script.contains("cxxbridge") {
                "cxxbridge"
            } else {
                "cargo"
            };
            return live_util::live_from_reproduce_sh(case, timeout_sec, cli);
        }
        LiveOutcome {
            ran: false,
            note: "no reproduce.sh".into(),
            live_log_path: None,
        }
    }
}
