use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct ConfigFile {
    pub testcase_root: Option<PathBuf>,
    pub label_root: Option<PathBuf>,
    pub checkers: Option<HashMap<String, bool>>,
    pub min_severity: Option<String>,
    pub live: Option<bool>,
    pub live_timeout_sec: Option<u64>,
    pub eval: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub testcase_root: Option<PathBuf>,
    pub label_root: Option<PathBuf>,
    pub checkers: HashMap<String, bool>,
    pub min_severity: String,
    pub live: bool,
    pub live_timeout_sec: u64,
    pub eval: bool,
}

impl Default for Config {
    fn default() -> Self {
        let mut checkers = HashMap::new();
        checkers.insert("tre".into(), true);
        checkers.insert("compile".into(), true);
        checkers.insert("layout".into(), true);
        checkers.insert("diff".into(), true);
        checkers.insert("idre".into(), false);
        checkers.insert("incomplete".into(), false);
        checkers.insert("dte".into(), false);
        checkers.insert("ufc_signature".into(), false);
        checkers.insert("tbe".into(), false);
        checkers.insert("cpi".into(), false);
        checkers.insert("misc".into(), false);
        Self {
            testcase_root: None,
            label_root: None,
            checkers,
            min_severity: "low".into(),
            live: false,
            live_timeout_sec: 60,
            eval: true,
        }
    }
}

impl Config {
    /// Bindgen-first closed loop: only TRE + MEM strong checkers.
    pub fn bindgen_tre_mem_profile() -> Self {
        let mut cfg = Self::default();
        for (_k, v) in cfg.checkers.iter_mut() {
            *v = false;
        }
        cfg.checkers.insert("tre".into(), true);
        cfg.checkers.insert("layout".into(), true);
        cfg.min_severity = "high".into();
        cfg.eval = true;
        cfg
    }

    /// Fine-grained causes batch 1+2+3+4.
    pub fn bindgen_sub_cause_batch1_profile() -> Self {
        let mut cfg = Self::bindgen_tre_mem_profile();
        cfg.checkers.insert("idre".into(), true);
        cfg.checkers.insert("incomplete".into(), true);
        cfg.checkers.insert("dte".into(), true);
        cfg.checkers.insert("ufc_signature".into(), true);
        cfg.checkers.insert("tbe".into(), true);
        cfg.checkers.insert("cpi".into(), true);
        cfg.checkers.insert("misc".into(), true);
        cfg.checkers.insert("extra".into(), true);
        // allow mid for static scans / heuristics
        cfg.min_severity = "mid".into();
        cfg
    }

    pub fn allows_severity(&self, severity: &str) -> bool {
        severity_rank(severity) >= severity_rank(&self.min_severity)
    }
}

fn severity_rank(s: &str) -> i32 {
    match s {
        "high" => 3,
        "mid" => 2,
        "low" => 1,
        _ => 0,
    }
}

pub fn load_config(path: Option<&Path>) -> Config {
    let mut cfg = Config::default();
    let candidate = path
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config.json"));
    if !candidate.is_file() {
        return cfg;
    }
    let Ok(text) = fs::read_to_string(&candidate) else {
        return cfg;
    };
    let Ok(file) = serde_json::from_str::<ConfigFile>(&text) else {
        return cfg;
    };
    if let Some(v) = file.testcase_root {
        cfg.testcase_root = Some(v);
    }
    if let Some(v) = file.label_root {
        cfg.label_root = Some(v);
    }
    if let Some(map) = file.checkers {
        for (k, v) in map {
            cfg.checkers.insert(k, v);
        }
    }
    if let Some(v) = file.min_severity {
        if matches!(v.as_str(), "high" | "mid" | "low") {
            cfg.min_severity = v;
        }
    }
    if let Some(v) = file.live {
        cfg.live = v;
    }
    if let Some(v) = file.live_timeout_sec {
        cfg.live_timeout_sec = v;
    }
    if let Some(v) = file.eval {
        cfg.eval = v;
    }
    cfg
}
