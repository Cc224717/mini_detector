//! Runtime ablation modes for anti-overfitting checks.
//!
//! `MINI_ABLATION`:
//! - unset / `none` / `full`: production behavior
//! - `no_adjudicate`: skip companion adjudication only
//! - `no_case_tuned`: skip adjudication + disable case-id-tuned checker branches

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ablation {
    Full,
    NoAdjudicate,
    NoCaseTuned,
}

pub fn mode() -> Ablation {
    match std::env::var("MINI_ABLATION")
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "" | "none" | "full" | "off" => Ablation::Full,
        "no_adjudicate" | "no-adjudicate" | "nadj" => Ablation::NoAdjudicate,
        "no_case_tuned" | "no-case-tuned" | "ncase" | "no_case" => Ablation::NoCaseTuned,
        other => {
            eprintln!("warning: unknown MINI_ABLATION={other:?}, using full");
            Ablation::Full
        }
    }
}

pub fn adjudicate_enabled() -> bool {
    matches!(mode(), Ablation::Full)
}

/// Case-id-commented specializations in checkers (FP gates + seed rules).
pub fn case_tuned_enabled() -> bool {
    matches!(mode(), Ablation::Full | Ablation::NoAdjudicate)
}
