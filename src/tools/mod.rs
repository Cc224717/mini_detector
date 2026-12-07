//! Per-tool thin adapters. One engine, three (or more) backends.

pub mod bindgen;
pub mod cbindgen;
pub mod cxx;
pub mod live_util;

use crate::models::Case;

#[derive(Debug, Clone)]
pub struct LiveOutcome {
    pub ran: bool,
    pub note: String,
    /// Absolute path to freshly written live log, if any.
    pub live_log_path: Option<String>,
}

pub trait ToolAdapter: Send + Sync {
    fn name(&self) -> &'static str;

    /// Optional live reproduce. Default: unsupported.
    fn live_reproduce(&self, _case: &Case, _timeout_sec: u64) -> LiveOutcome {
        LiveOutcome {
            ran: false,
            note: format!("{} live adapter not implemented yet", self.name()),
            live_log_path: None,
        }
    }
}

pub fn adapter_for(tool: &str) -> Box<dyn ToolAdapter> {
    match tool {
        "bindgen" => Box::new(bindgen::BindgenAdapter),
        "cbindgen" => Box::new(cbindgen::CbindgenAdapter),
        "cxx" => Box::new(cxx::CxxAdapter),
        other => Box::new(UnknownAdapter(other.to_string())),
    }
}

struct UnknownAdapter(String);

impl ToolAdapter for UnknownAdapter {
    fn name(&self) -> &'static str {
        "unknown"
    }

    fn live_reproduce(&self, _case: &Case, _timeout_sec: u64) -> LiveOutcome {
        LiveOutcome {
            ran: false,
            note: format!("no adapter for tool {}", self.0),
            live_log_path: None,
        }
    }
}
