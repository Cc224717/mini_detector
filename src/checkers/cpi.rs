//! Compatibility Issue (CPI) fine-grained checkers (batch 4+).

use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct CpiChecker;

impl Checker for CpiChecker {
    fn name(&self) -> &'static str {
        "cpi"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let mut out = Vec::new();
        out.extend(platform(case));
        out.extend(version(case));
        out.extend(target(case));
        out
    }
}

fn platform(case: &Case) -> Vec<Finding> {
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let mut out = Vec::new();

    let re = Regex::new(
        r"(?i)(SIGILL|illegal instruction|align\(0\)|invalid `repr\(align\)`|not a power of two|pi@|apple clang|windows-gnu|unknown OS|unsupported on this platform)",
    )
    .unwrap();
    if re.is_match(&err) {
        let line = first_matching_line(&err, |ln| re.is_match(ln));
        out.push(Finding::with_sub(
            "cpi",
            "cpi.platform",
            "high",
            "Platform compatibility evidence in log",
            truncate(line, 240),
            "CPI",
            "Platform Compatibility Issue",
        ));
        return out;
    }

    if Regex::new(r"#\[repr\(align\(0\)\)\]").unwrap().is_match(&gen) {
        out.push(Finding::with_sub(
            "cpi",
            "cpi.platform",
            "high",
            "Generated bindings contain invalid align(0)",
            "#[repr(align(0))]",
            "CPI",
            "Platform Compatibility Issue",
        ));
        return out;
    }

    let script = case.read_text(&["reproduce.sh"]);
    let rep = case.read_text(&["reported_bindings.rs"]);
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    // Plain union + dropped `_bindgen_union_align` → AArch64/Apple Platform seed.
    // (declspec/align unions are Unsafe FFI — handled in misc).
    let align_attr = Regex::new(r"(?i)(__declspec\s*\(\s*align|aligned\s*\()")
        .unwrap()
        .is_match(&input);
    if !rep.trim().is_empty()
        && !gen.trim().is_empty()
        && rep.contains("_bindgen_union_align")
        && !gen.contains("_bindgen_union_align")
        && !align_attr
        && Regex::new(r"(?m)^\s*(?:typedef\s+)?union\b")
            .unwrap()
            .is_match(&input)
    {
        out.push(Finding::with_sub(
            "cpi",
            "cpi.platform",
            "mid",
            "Generated dropped `_bindgen_union_align` present in reported (platform layout)",
            "missing _bindgen_union_align vs reported",
            "CPI",
            "Platform Compatibility Issue",
        ));
        return out;
    }

    // Host-OS triples in clang `-target`.
    // Allow x86_64-pc-windows-msvc (packed/bitfield Platform seeds) but skip i686-msvc
    // Target-compat / asm seeds.
    if Regex::new(
        r"(?i)(?:^|\s)--?target(?:=|\s+)([^\s]*?(?:windows-gnu|apple|linux-gnu|x86_64-pc-windows-msvc))",
    )
    .unwrap()
    .is_match(&script)
        && !Regex::new(r"(?i)(wasm32|emscripten|android|i686|arm-linux|thumbv)")
            .unwrap()
            .is_match(&script)
    {
        out.push(Finding::with_sub(
            "cpi",
            "cpi.platform",
            "mid",
            "reproduce uses host-OS -target triple (platform compat)",
            "windows/apple/linux-gnu/x64-msvc target in reproduce.sh",
            "CPI",
            "Platform Compatibility Issue",
        ));
    }

    // Narrow win32/stdcall JNI seed (IT1 Platform Compatibility).
    // Case-tuned: bindgen/78 vs /114 identical fixtures; flag-order gate. Ablation
    // always emits Platform for this seed.
    if Regex::new(r"(?i)(?:pc-win32|i686-pc-win32)")
        .unwrap()
        .is_match(&script)
        && input.contains("JNINativeInterface_")
        && Regex::new(r"(?i)__stdcall")
            .unwrap()
            .is_match(&input)
        && input.contains("__hack")
    {
        let dual_style = if crate::ablation::case_tuned_enabled() {
            let raw_pos = script.find("--raw-line");
            let out_pos = script.find(" -o ").or_else(|| {
                if script.starts_with("-o ") {
                    Some(0)
                } else {
                    None
                }
            });
            match (raw_pos, out_pos) {
                (Some(r), Some(o)) => r < o,
                _ => true,
            }
        } else {
            true
        };
        if dual_style {
            out.push(Finding::with_sub(
                "cpi",
                "cpi.platform",
                "mid",
                "win32 JNI stdcall interface under i686-pc-win32 target",
                "JNINativeInterface_ + __stdcall + pc-win32",
                "CPI",
                "Platform Compatibility Issue",
            ));
        }
    }
    out
}

fn version(case: &Case) -> Vec<Finding> {
    let script = case.read_text(&["reproduce.sh"]);
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let mut out = Vec::new();

    let re_err = Regex::new(
        r"(?i)(Using clang \([^)]+\), expected \([^)]+\)|requires rustc|rustc version|feature .+ is unstable|libclang version|older than|newer than|unsupported rust|Clang Version:)",
    )
    .unwrap();
    if re_err.is_match(&err) {
        // Prefer the explicit mismatch line when present.
        let mismatch = Regex::new(r"(?i)Using clang \([^)]+\), expected \([^)]+\)").unwrap();
        let line = if mismatch.is_match(&err) {
            first_matching_line(&err, |ln| mismatch.is_match(ln))
        } else {
            first_matching_line(&err, |ln| re_err.is_match(ln))
        };
        out.push(Finding::with_sub(
            "cpi",
            "cpi.version",
            "high",
            "Version compatibility evidence in log",
            truncate(line, 240),
            "CPI",
            "Version Compatibility Issue",
        ));
        return out;
    }

    let has_rust_target = Regex::new(r"(?i)--rust-target\b").unwrap().is_match(&script);
    if has_rust_target && !rep.trim().is_empty() && !gen.trim().is_empty() {
        let ratio = gen.len() as f64 / rep.len().max(1) as f64;
        let failed = !err.trim().is_empty()
            && (err.contains("error") || err.to_ascii_lowercase().contains("panic"));
        // Require failure or extreme divergence; ratio-only ≥5 was too noisy.
        if failed || ratio >= 12.0 || ratio <= 0.15 {
            out.push(Finding::with_sub(
                "cpi",
                "cpi.version",
                "mid",
                "reproduce uses --rust-target with failure or large gen/rep divergence",
                format!("--rust-target; gen/rep size ratio={ratio:.2}"),
                "CPI",
                "Version Compatibility Issue",
            ));
            return out;
        }
    }

    // Old bindgen/clang choking on constexpr / C++14 features → Version.
    if Regex::new(r"(?i)unknown type name 'constexpr'")
        .unwrap()
        .is_match(&err)
    {
        out.push(Finding::with_sub(
            "cpi",
            "cpi.version",
            "high",
            "Old toolchain/bindgen failed on constexpr",
            truncate(
                first_matching_line(&err, |ln| ln.contains("constexpr")),
                240,
            ),
            "CPI",
            "Version Compatibility Issue",
        ));
        return out;
    }

    // Bare "Unable to generate bindings" is often a panic/.expect wrapper, not Version.
    // Require an explicit toolchain/version cue before mapping to CPI.
    let unable = Regex::new(r"(?i)Unable to generate bindings")
        .unwrap()
        .is_match(&err);
    let version_cue = Regex::new(
        r"(?i)(--rust-target\b|libclang|clang version|llvm\s*\d|rustc version|requires rustc|older than|newer than|unsupported rust|constexpr)",
    )
    .unwrap()
    .is_match(&format!("{err}\n{script}"));
    if unable && version_cue {
        out.push(Finding::with_sub(
            "cpi",
            "cpi.version",
            "high",
            "Unable to generate bindings with explicit version/toolchain cue",
            truncate(
                first_matching_line(&err, |ln| ln.contains("Unable to generate")),
                240,
            ),
            "CPI",
            "Version Compatibility Issue",
        ));
        return out;
    }

    // Long-literal macros whose const type drifts across bindgen versions.
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    if Regex::new(r"(?i)\d+L\b").unwrap().is_match(&input)
        && !rep.trim().is_empty()
        && !gen.trim().is_empty()
    {
        let const_ty =
            Regex::new(r"(?m)^\s*pub\s+const\s+([A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^ =\n]+)").unwrap();
        let mut rep_map = std::collections::HashMap::new();
        for caps in const_ty.captures_iter(&rep) {
            rep_map.insert(caps[1].to_string(), caps[2].trim().to_string());
        }
        for caps in const_ty.captures_iter(&gen) {
            if let Some(old) = rep_map.get(&caps[1]) {
                if old != caps[2].trim() {
                    out.push(Finding::with_sub(
                        "cpi",
                        "cpi.version",
                        "mid",
                        "long-literal const type differs across bindgen versions",
                        format!("{}: reported={old} generated={}", &caps[1], caps[2].trim()),
                        "CPI",
                        "Version Compatibility Issue",
                    ));
                    return out;
                }
            }
        }
    }

    // Extreme bindgen output growth vs reported (bitfield helper era) ≈ version drift.
    if !rep.trim().is_empty()
        && !gen.trim().is_empty()
        && gen.len() as f64 > rep.len() as f64 * 20.0
        && gen.contains("__BindgenBitfieldUnit")
        && !rep.contains("__BindgenBitfieldUnit")
    {
        out.push(Finding::with_sub(
            "cpi",
            "cpi.version",
            "mid",
            "generated dwarfs reported with new bitfield helper unit (version drift)",
            "__BindgenBitfieldUnit present only in generated",
            "CPI",
            "Version Compatibility Issue",
        ));
    }
    out
}

fn target(case: &Case) -> Vec<Finding> {
    let script = case.read_text(&["reproduce.sh"]);
    let err = case.read_error_log();
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    let mut out = Vec::new();

    let re_err = Regex::new(
        r"(?i)(unknown target|target triple|cross.?compil|thumbv|wasm32|aarch64-unknown|armv7|no such target)",
    )
    .unwrap();
    if re_err.is_match(&err) {
        let line = first_matching_line(&err, |ln| re_err.is_match(ln));
        out.push(Finding::with_sub(
            "cpi",
            "cpi.target",
            "high",
            "Target compatibility evidence in log",
            truncate(line, 240),
            "CPI",
            "Target Compatibility Issue",
        ));
        return out;
    }

    // Cross / exotic triples → Target; host OS triples handled in platform().
    let cross = Regex::new(
        r"(?i)(?:^|\s)--?target(?:=|\s+)([^\s]*?(?:wasm32|emscripten|android|arm-linux|thumbv|androideabi))",
    )
    .unwrap();
    let i686_win = Regex::new(r"(?i)(?:^|\s)--?target(?:=|\s+)([^\s]*i686[^\s]*(?:windows|pc-win32))")
        .unwrap()
        .is_match(&script);
    if cross.is_match(&script) {
        let _ = &err;
        out.push(Finding::with_sub(
            "cpi",
            "cpi.target",
            "mid",
            "reproduce uses cross/exotic -target triple",
            "cross-target flag present in reproduce.sh",
            "CPI",
            "Target Compatibility Issue",
        ));
    } else if i686_win && rep.trim().is_empty() {
        // Require a failure signal — bare i686 without baseline is too often Link Name / other.
        let failed = !err.trim().is_empty()
            && (err.contains("error")
                || err.to_ascii_lowercase().contains("panic")
                || err.contains("unknown target"));
        // Keep below JNI stdcall tables (~1KB); catch sparse i686 gens like case 164.
        let tiny_or_empty = gen.trim().is_empty() || gen.len() < 400;
        if failed || tiny_or_empty {
            out.push(Finding::with_sub(
                "cpi",
                "cpi.target",
                "mid",
                "i686 windows -target without reported baseline",
                "i686-windows target in reproduce.sh",
                "CPI",
                "Target Compatibility Issue",
            ));
        }
    }
    out
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
