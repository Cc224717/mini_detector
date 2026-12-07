//! Lightweight helpers for comparing generated vs reported bindings.

/// Strip noise so formatting / banners do not dominate.
pub fn normalize_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim_end().to_string())
        .filter(|line| {
            let t = line.trim();
            if t.is_empty() {
                return false;
            }
            if t.starts_with("/* automatically generated") {
                return false;
            }
            if t.starts_with("//") {
                return false;
            }
            true
        })
        .collect()
}

pub fn joined(text: &str) -> String {
    normalize_lines(text).join("\n")
}

/// Extract `pub fn name(...)` / `pub unsafe fn` signatures roughly.
pub fn extract_fn_sigs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.contains("fn ") && (t.starts_with("pub ") || t.contains("pub fn") || t.contains("pub unsafe fn"))
        {
            if let Some(idx) = t.find("fn ") {
                out.push(t[idx..].trim_end_matches(';').trim().to_string());
            }
        }
    }
    out
}

pub fn extract_consts(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("pub const ") {
            if let Some((name, rhs)) = rest.split_once(':') {
                let name = name.trim().to_string();
                // Keep type+value so `[u8; 16]` vs `[u8; 15]` is visible.
                let whole = rhs.trim().trim_end_matches(';').trim().to_string();
                let val = rhs
                    .split('=')
                    .nth(1)
                    .unwrap_or("")
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .to_string();
                if !name.is_empty() {
                    // Prefer whole annotation when present.
                    out.push((name, if whole.contains('=') { whole } else { val }));
                }
            }
        }
    }
    out
}


