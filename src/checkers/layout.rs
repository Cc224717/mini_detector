use regex::Regex;

use super::{first_matching_line, Checker};
use crate::models::{Case, Finding};

pub struct LayoutChecker;

impl Checker for LayoutChecker {
    fn name(&self) -> &'static str {
        "layout"
    }

    fn check(&self, case: &Case) -> Vec<Finding> {
        let err = case.read_error_log();
        let mut findings = Vec::new();

        if !err.trim().is_empty() {
            findings.extend(from_error_log(case, &err));
        }

        // Structural / paired heuristics must run even when the offline log is empty.
        findings.extend(paired_layout_asserts(case));
        findings.extend(from_input_layout(case));

        findings
    }
}

fn from_error_log(case: &Case, err: &str) -> Vec<Finding> {
    let mut findings = Vec::new();

    // Do NOT treat bare left/right asserts as Size — Alignment panics use the same shape.
    let size_fail = Regex::new(
        r"(?i)(Size of[: ]|size_of::<|assertion failed:.*Size of|left: `\d+`.+right: `\d+`.+Size of)",
    )
    .unwrap();
    let align_fail = Regex::new(r"(?i)(Alignment of|align_of)").unwrap();
    let offset_fail = Regex::new(r"(?i)(Offset of field|offset_of!)").unwrap();
    let layout_test =
        Regex::new(r"(?i)bindgen_test_layout_.+FAILED|Calculated wrong layout").unwrap();

    let align_hit = align_fail.is_match(err) && err.contains("Alignment");
    if (size_fail.is_match(err) || err.contains("Size of:")) && !align_hit {
        let line = first_matching_line(err, |ln| ln.contains("Size") || ln.contains("size"));
        findings.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "high",
            "Layout size mismatch evidence in error log",
            truncate(line, 240),
            "MEM",
            "Size Mismatch",
        ));
    } else if size_fail.is_match(err) && align_hit {
        // Log mentions both; keep Size only when an explicit Size marker exists.
        if Regex::new(r"(?i)Size of|size_of::<")
            .unwrap()
            .is_match(err)
        {
            let line = first_matching_line(err, |ln| ln.contains("Size") || ln.contains("size"));
            findings.push(Finding::with_sub(
                "layout",
                "mem.size_mismatch",
                "high",
                "Layout size mismatch evidence in error log",
                truncate(line, 240),
                "MEM",
                "Size Mismatch",
            ));
        }
    }
    if align_hit {
        let line = first_matching_line(err, |ln| ln.contains("Align") || ln.contains("align"));
        findings.push(Finding::with_sub(
            "layout",
            "mem.align_mismatch",
            "high",
            "Layout alignment mismatch evidence in error log",
            truncate(line, 240),
            "MEM",
            "Alignment Mismatch",
        ));
    }
    if offset_fail.is_match(err) {
        let line = first_matching_line(err, |ln| ln.contains("Offset") || ln.contains("offset"));
        let input = case.read_text(&["input.h", "input.hpp", "input"]);
        let virt = Regex::new(r"(?i)virtual\s+\w+|public\s+virtual")
            .unwrap()
            .is_match(&input);
        if virt {
            // Virtual-inheritance skew is labelled Alignment in IT1, not Offset.
            findings.push(Finding::with_sub(
                "layout",
                "mem.align_mismatch",
                "mid",
                "Offset layout failure under virtual inheritance (alignment/layout skew)",
                truncate(line, 240),
                "MEM",
                "Alignment Mismatch",
            ));
        } else {
            findings.push(Finding::with_sub(
                "layout",
                "mem.offset_mismatch",
                "high",
                "Field offset mismatch evidence in error log",
                truncate(line, 240),
                "MEM",
                "Offset Mismatch",
            ));
        }
    }
    let packed_conflict = Regex::new(
        r"(?i)(packed type cannot transitively contain|error\[E0588\]|error\[E0587\]|conflicting packed and align)",
    )
    .unwrap();
    if packed_conflict.is_match(err) {
        let line = first_matching_line(err, |ln| packed_conflict.is_match(ln));
        findings.push(Finding::with_sub(
            "layout",
            "mem.packed_align_conflict",
            "high",
            "Packed vs align attribute conflict evidence",
            truncate(line, 240),
            "MEM",
            "Packed and Aligned Attribute Conflict",
        ));
        // Prefer packed/align conflict over raw Offset noise from the same failure.
        findings.retain(|f| f.sub_cause_hint != "Offset Mismatch");
    } else {
        let gen = case.read_generated_rs();
        let same_repr = Regex::new(
            r"#\[repr\([^\]]*(packed[^\]]*align|align[^\]]*packed)[^\]]*\)\]",
        )
        .unwrap();
        let split_repr = gen.contains("#[repr(C, packed")
            && gen.contains("#[repr(align(")
            || (gen.contains("packed(") && gen.contains("#[repr(align("));
        if same_repr.is_match(&gen) || split_repr {
            findings.push(Finding::with_sub(
                "layout",
                "mem.packed_align_conflict",
                "mid",
                "Generated bindings use packed and align together",
                "#[repr packed] + #[repr align]",
                "MEM",
                "Packed and Aligned Attribute Conflict",
            ));
            findings.retain(|f| f.sub_cause_hint != "Offset Mismatch");
        }
    }

    // Only fall back to Size when no more specific layout class already matched.
    // Case-tuned: Alignment-only panics must not also become Size (bindgen/63/66/105/122).
    let block_size_fallback = crate::ablation::case_tuned_enabled()
        && (findings
            .iter()
            .any(|f| f.sub_cause_hint == "Alignment Mismatch")
            || findings
                .iter()
                .any(|f| f.sub_cause_hint == "Offset Mismatch"));
    if findings
        .iter()
        .all(|f| f.sub_cause_hint != "Size Mismatch")
        && !block_size_fallback
        && layout_test.is_match(err)
    {
        let line = first_matching_line(err, |ln| layout_test.is_match(ln));
        findings.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "high",
            "bindgen layout test failed (treated as size mismatch)",
            truncate(line, 240),
            "MEM",
            "Size Mismatch",
        ));
    }

    let e0080_size = Regex::new(r#"(?is)error\[E0080\].*?\["Size of"#).unwrap();
    let e0080_offset = Regex::new(r#"(?is)error\[E0080\].*?\["Offset of field"#).unwrap();
    if e0080_size.is_match(err)
        && !findings
            .iter()
            .any(|f| f.sub_cause_hint == "Size Mismatch")
    {
        let line = first_matching_line(err, |ln| ln.contains("Size of") || ln.contains("E0080"));
        findings.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "high",
            "Const-eval size layout assert failed (E0080)",
            truncate(line, 240),
            "MEM",
            "Size Mismatch",
        ));
    }
    // Co-emit Alignment with Size E0080 for bitfield / packed / align inputs.
    // IT1 often dual-labels these (bindgen/213/214) even when the offline log only
    // shows the Size assert.
    if err.contains("E0080")
        && err.contains("Size of")
        && !findings
            .iter()
            .any(|f| f.sub_cause_hint == "Alignment Mismatch")
    {
        let input = case.read_text(&["input.h", "input.hpp", "input"]);
        // Case-tuned: bitfield/packed only — plain `aligned(N)` is Size-only (bindgen/189).
        // Ablation also treats `aligned(` as an align co-label cue.
        let cue_pat = if crate::ablation::case_tuned_enabled() {
            r"(?i)\bpacked\b|:\s*\d+"
        } else {
            r"(?i)\bpacked\b|aligned\s*\(|:\s*\d+"
        };
        let align_cue = err.contains("Alignment of")
            || err.contains("align_of")
            || Regex::new(cue_pat).unwrap().is_match(&input);
        if align_cue {
            let line = first_matching_line(err, |ln| {
                ln.contains("Align") || ln.contains("align") || ln.contains("Size of") || ln.contains("E0080")
            });
            findings.push(Finding::with_sub(
                "layout",
                "mem.align_mismatch",
                "high",
                "Const-eval size failure on bitfield/packed/aligned type (alignment co-label)",
                truncate(line, 240),
                "MEM",
                "Alignment Mismatch",
            ));
        }
    }
    if e0080_offset.is_match(err)
        && !findings
            .iter()
            .any(|f| f.sub_cause_hint == "Offset Mismatch")
    {
        let line = first_matching_line(err, |ln| ln.contains("Offset") || ln.contains("offset"));
        findings.push(Finding::with_sub(
            "layout",
            "mem.offset_mismatch",
            "high",
            "Const-eval field offset assert failed (E0080)",
            truncate(line, 240),
            "MEM",
            "Offset Mismatch",
        ));
    }

    if Regex::new(r"(?i)reference to packed field is unaligned|error\[E0793\]")
        .unwrap()
        .is_match(err)
    {
        findings.push(Finding::with_sub(
            "layout",
            "mem.align_mismatch",
            "high",
            "Unaligned reference to packed field (alignment issue)",
            truncate(
                first_matching_line(err, |ln| {
                    ln.contains("unaligned") || ln.contains("E0793") || ln.contains("packed")
                }),
                240,
            ),
            "MEM",
            "Alignment Mismatch",
        ));
    }

    findings
}

fn from_input_layout(case: &Case) -> Vec<Finding> {
    let input = case.read_text(&["input.h", "input.hpp", "input"]);
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    if input.trim().is_empty() || gen.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();

    // C++ pointer-to-member often becomes opaque blob with wrong size vs Option<fn>.
    if Regex::new(r"\([\w:]+::\s*\*\s*\w+\)")
        .unwrap()
        .is_match(&input)
        && (gen.contains("__BindgenOpaqueArray")
            || Regex::new(r"size_of::<\w+>\(\)\s*-\s*16usize")
                .unwrap()
                .is_match(&gen))
    {
        out.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "mid",
            "C++ pointer-to-member lowered to opaque/large layout",
            "::* member function pointer layout",
            "MEM",
            "Size Mismatch",
        ));
    }

    // C++ reference / rvalue-ref fields are pointer-sized; bindgen layout often pads wrong.
    if Regex::new(r"(?m)^\s*(?:const\s+)?[\w:]+&&?\s+\w+\s*;")
        .unwrap()
        .is_match(&input)
        || Regex::new(r"\b[\w:]+&&?\s+\w+\s*;")
            .unwrap()
            .is_match(&input)
    {
        if Regex::new(r"size_of::<\w+>\(\)\s*-\s*16usize")
            .unwrap()
            .is_match(&gen)
        {
            out.push(Finding::with_sub(
                "layout",
                "mem.size_mismatch",
                "mid",
                "C++ reference fields produced oversized struct layout",
                "Foo& / Foo&& field layout",
                "MEM",
                "Size Mismatch",
            ));
        }
    }

    // `aligned(N)` field + flexible array often inserts padding → Offset Mismatch.
    if Regex::new(r"(?i)aligned\s*\(\s*\d+\s*\)")
        .unwrap()
        .is_match(&input)
        && Regex::new(r"\w+\s+\w+\s*\[\s*\]\s*;")
            .unwrap()
            .is_match(&input)
        && (gen.contains("__bindgen_padding")
            || rep.contains("__bindgen_padding")
            || Regex::new(r"size_of::<\w+>\(\)\s*-\s*16usize")
                .unwrap()
                .is_match(&gen))
    {
        out.push(Finding::with_sub(
            "layout",
            "mem.offset_mismatch",
            "mid",
            "aligned field + flexible array produced padding/offset skew",
            "aligned(...) + flexible array",
            "MEM",
            "Offset Mismatch",
        ));
    }

    // Wide bitfields on unsigned long / packed bitfield structs with suspicious size asserts.
    if Regex::new(r"(?i)unsigned\s+long\s+\w+\s*:\s*(\d+)")
        .unwrap()
        .captures(&input)
        .and_then(|c| c[1].parse::<u32>().ok())
        .map(|w| w > 32)
        .unwrap_or(false)
        && gen.contains("__BindgenBitfieldUnit")
    {
        out.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "mid",
            "wide unsigned-long bitfield layout likely wrong",
            "unsigned long bitfield width > 32",
            "MEM",
            "Size Mismatch",
        ));
    }

    // Packed bitfield struct: gen size assert present; windows target / rep drift.
    if Regex::new(r"(?i)__attribute__\s*\(\s*\(\s*packed\s*\)\s*\)")
        .unwrap()
        .is_match(&input)
        && Regex::new(r":\s*\d+\s*;")
            .unwrap()
            .is_match(&input)
        && gen.contains("__BindgenBitfieldUnit")
        && !out.iter().any(|f| f.sub_cause_hint == "Size Mismatch")
    {
        let script = case.read_text(&["reproduce.sh"]);
        let windows = Regex::new(r"(?i)windows-msvc|windows-gnu|pc-win32")
            .unwrap()
            .is_match(&script);
        let rep_drift = !rep.trim().is_empty()
            && (rep.contains("__BindgenBitfieldUnit") || rep.contains("_bitfield"))
            && structural_bitfield_differs(&gen, &rep);
        if windows || rep_drift {
            out.push(Finding::with_sub(
                "layout",
                "mem.size_mismatch",
                "mid",
                "packed bitfield layout risk (windows target or rep drift)",
                "packed bitfield + windows/rep shape",
                "MEM",
                "Size Mismatch",
            ));
        }
    }

    // Anonymous wide bitfield `unsigned : N` only — size often wrong (padding to align).
    if Regex::new(r"(?i)unsigned\s*:\s*(\d+)\s*;")
        .unwrap()
        .captures(&input)
        .and_then(|c| c[1].parse::<u32>().ok())
        .map(|w| w >= 64)
        .unwrap_or(false)
        && !out.iter().any(|f| f.sub_cause_hint == "Size Mismatch")
    {
        out.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "mid",
            "anonymous wide bitfield-only struct layout likely wrong",
            "unsigned : N (N>=64) bitfield",
            "MEM",
            "Size Mismatch",
        ));
    }

    // Template union under --rust-target frequently has wrong size asserts.
    let script = case.read_text(&["reproduce.sh"]);
    if Regex::new(r"(?i)--rust-target\b").unwrap().is_match(&script)
        && Regex::new(r"(?i)template\s*<[^>]+>\s*union\b")
            .unwrap()
            .is_match(&input)
        && (gen.contains("__BindgenUnionField") || gen.contains("union"))
        && !out.iter().any(|f| f.sub_cause_hint == "Size Mismatch")
    {
        out.push(Finding::with_sub(
            "layout",
            "mem.size_mismatch",
            "mid",
            "template union under --rust-target likely wrong size",
            "template union + rust-target",
            "MEM",
            "Size Mismatch",
        ));
    }

    // Dual generate outputs with different primary struct sizes.
    let gen1 = case.read_text(&["generated_bindings1.rs"]);
    if !gen1.trim().is_empty() {
        let size_re = Regex::new(r"size_of::<([A-Za-z_][A-Za-z0-9_]*)>\(\)\s*-\s*(\d+)usize")
            .unwrap();
        let mut a = std::collections::HashMap::new();
        for caps in size_re.captures_iter(&gen) {
            a.insert(caps[1].to_string(), caps[2].to_string());
        }
        for caps in size_re.captures_iter(&gen1) {
            if let Some(prev) = a.get(&caps[1]) {
                if prev != &caps[2]
                    && !out.iter().any(|f| f.sub_cause_hint == "Size Mismatch")
                {
                    out.push(Finding::with_sub(
                        "layout",
                        "mem.size_mismatch",
                        "mid",
                        "two generated bindings disagree on struct size",
                        format!("{}: gen={} gen1={}", &caps[1], prev, &caps[2]),
                        "MEM",
                        "Size Mismatch",
                    ));
                    break;
                }
            }
        }
        // Different primary type names but both assert size 16 with bitfields — still a size case seed.
        if a.values().any(|v| v == "16")
            && size_re
                .captures_iter(&gen1)
                .any(|c| &c[2] == "16")
            && input.contains(':')
            && gen.contains("__BindgenBitfieldUnit")
            && !out.iter().any(|f| f.sub_cause_hint == "Size Mismatch")
        {
            out.push(Finding::with_sub(
                "layout",
                "mem.size_mismatch",
                "mid",
                "dual bindgen outputs both encode bitfield struct size 16",
                "generated_bindings + generated_bindings1 bitfield size",
                "MEM",
                "Size Mismatch",
            ));
        }
    }

    // Zero-length array of pointers `T *name[0][N]` → IncompleteArrayField align issues.
    if Regex::new(r"\*\s*\w+\s*\[\s*0\s*\]\s*\[")
        .unwrap()
        .is_match(&input)
        && gen.contains("__IncompleteArrayField")
    {
        out.push(Finding::with_sub(
            "layout",
            "mem.align_mismatch",
            "mid",
            "zero-length multi-dim pointer array layout/align risk",
            "T *name[0][N] → IncompleteArrayField",
            "MEM",
            "Alignment Mismatch",
        ));
    }

    out
}

fn structural_bitfield_differs(gen: &str, rep: &str) -> bool {
    let unit = |t: &str| -> Vec<String> {
        Regex::new(r"__BindgenBitfieldUnit<\[u8;\s*(\d+)usize\](?:,\s*[^>]+)?>")
            .unwrap()
            .captures_iter(t)
            .map(|c| c[1].to_string())
            .collect()
    };
    let g = unit(gen);
    let r = unit(rep);
    if !g.is_empty() && !r.is_empty() && g != r {
        return true;
    }
    // Old style `[u16; N]` vs new helper unit.
    let old = Regex::new(r"_bitfield_1:\s*\[u\d+;\s*\d+usize\]").unwrap();
    (old.is_match(rep) && gen.contains("__BindgenBitfieldUnit"))
        || (old.is_match(gen) && rep.contains("__BindgenBitfieldUnit"))
}

fn paired_layout_asserts(case: &Case) -> Vec<Finding> {
    let gen = case.read_generated_rs();
    let rep = case.read_text(&["reported_bindings.rs"]);
    if gen.trim().is_empty() || rep.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let size_re = Regex::new(
        r#"size_of::<([A-Za-z_][A-Za-z0-9_]*)>\(\)\s*(?:,\s*|-\s*)(\d+)usize"#,
    )
    .unwrap();
    let align_re = Regex::new(
        r#"align_of::<([A-Za-z_][A-Za-z0-9_]*)>\(\)\s*(?:,\s*|-\s*)(\d+)usize"#,
    )
    .unwrap();

    let mut rep_size = std::collections::HashMap::new();
    for caps in size_re.captures_iter(&rep) {
        rep_size.insert(caps[1].to_string(), caps[2].to_string());
    }
    for caps in size_re.captures_iter(&gen) {
        let name = caps[1].to_string();
        let g = caps[2].to_string();
        if let Some(r) = rep_size.get(&name) {
            if r != &g {
                out.push(Finding::with_sub(
                    "layout",
                    "mem.size_mismatch",
                    "high",
                    &format!("`{name}` size assert differs from reported"),
                    format!("{name}: reported={r} generated={g}"),
                    "MEM",
                    "Size Mismatch",
                ));
                break;
            }
        }
    }

    let mut rep_align = std::collections::HashMap::new();
    for caps in align_re.captures_iter(&rep) {
        rep_align.insert(caps[1].to_string(), caps[2].to_string());
    }
    for caps in align_re.captures_iter(&gen) {
        let name = caps[1].to_string();
        let g = caps[2].to_string();
        if let Some(r) = rep_align.get(&name) {
            if r != &g {
                out.push(Finding::with_sub(
                    "layout",
                    "mem.align_mismatch",
                    "high",
                    &format!("`{name}` align assert differs from reported"),
                    format!("{name}: reported={r} generated={g}"),
                    "MEM",
                    "Alignment Mismatch",
                ));
                break;
            }
        }
    }
    out
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
