use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::discover::workspace_root;
use crate::models::Case;

pub fn default_label_root() -> PathBuf {
    workspace_root()
        .join("paper_resources")
        .join("IT1")
        .join("labelling_bugs")
}

pub type LabelMap = HashMap<(String, String), LabelInfo>;

#[derive(Debug, Clone, Default)]
pub struct LabelInfo {
    pub title: String,
    pub status: String,
    pub cause_high: String,
    pub cause_sub: String,
    pub symptom: String,
    pub issue_link: String,
}

fn strip_bom(mut text: String) -> String {
    if text.starts_with('\u{feff}') {
        text = text.trim_start_matches('\u{feff}').to_string();
    }
    text
}

pub fn load_labels(label_root: Option<&Path>) -> Result<LabelMap> {
    let root = label_root
        .map(Path::to_path_buf)
        .unwrap_or_else(default_label_root);
    let mut out = LabelMap::new();

    for tool in ["bindgen", "cbindgen", "cxx"] {
        let path = root.join(format!("{tool}-labels.csv"));
        if !path.is_file() {
            continue;
        }
        let mut raw = String::new();
        File::open(&path)
            .with_context(|| format!("open {}", path.display()))?
            .read_to_string(&mut raw)?;
        let raw = strip_bom(raw);

        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(raw.as_bytes());

        for row in reader.deserialize::<HashMap<String, String>>() {
            let row = row.with_context(|| format!("parse {}", path.display()))?;
            let cid = row.get("id").map(|s| s.trim().to_string()).unwrap_or_default();
            if cid.is_empty() {
                continue;
            }
            out.insert(
                (tool.to_string(), cid),
                LabelInfo {
                    title: row.get("Title").cloned().unwrap_or_default(),
                    status: row.get("Status").cloned().unwrap_or_default(),
                    cause_high: row
                        .get("Cause (high-level)")
                        .cloned()
                        .unwrap_or_default(),
                    cause_sub: row
                        .get("Cause (sub-category)")
                        .cloned()
                        .unwrap_or_default(),
                    symptom: row.get("Symptom").cloned().unwrap_or_default(),
                    issue_link: row.get("Issue Link").cloned().unwrap_or_default(),
                },
            );
        }
    }
    Ok(out)
}

pub fn attach_labels(cases: &mut [Case], labels: &LabelMap) {
    for case in cases {
        if let Some(info) = labels.get(&(case.tool.clone(), case.case_id.clone())) {
            case.title = info.title.clone();
            case.status = info.status.clone();
            case.cause_high = info.cause_high.clone();
            case.cause_sub = info.cause_sub.clone();
            case.symptom = info.symptom.clone();
            case.issue_link = info.issue_link.clone();
        }
    }
}
