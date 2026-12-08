"""Build synthetic cases from extended_high 67 and score high-level then sub-cause."""

from __future__ import annotations

import csv
import json
import re
import subprocess
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DET = ROOT / "mini_detector"
SRC = (
    ROOT
    / "paper_resources"
    / "post_paper_bugs_202503_202609"
    / "06_extended_unlabeled_bugish"
)
CASE_ROOT = DET / "out" / "ext67_cases"
LABEL_ROOT = DET / "out" / "ext67_labels"
OUT_JSON = DET / "out" / "ext67_eval.json"
OUT_REPORT = DET / "out" / "ext67_report.json"

HIGH_ALIASES = {
    "tre": "TRE",
    "tool runtime error": "TRE",
    "tbe": "TBE",
    "tool behavior error": "TBE",
    "mem": "MEM",
    "ufc": "UFC",
    "inc": "INC",
    "cpi": "CPI",
    "idre": "IDRE",
    "dte": "DTE",
    "imre": "IMRE",
    "usc": "FSV",
    "fsv": "FSV",
    "ffi-safety violation": "FSV",
    "irc": "IRC",
}

SUB_ALIASES = {
    "duplicated definition": "Duplicate Definition",
    "duplicate definition": "Duplicate Definition",
    "infinite loop / recursion": "Infinite Loop/Recursion",
    "infinite loop/recursion": "Infinite Loop/Recursion",
    "segmentation fault": "SIGSEGV",
    "sigsegv": "SIGSEGV",
    "missing derived traits": "Missing Derived Trait",
    "wrong derived traits": "Wrong Derived Trait",
    "packed and aligned attribute conflict issue": "Packed and Aligned Attribute Conflict",
}


def norm_high(raw: str) -> set[str]:
    out = set()
    for part in re.split(r"[;,]", raw or ""):
        p = part.strip()
        if not p or p.lower() == "nan":
            continue
        out.add(HIGH_ALIASES.get(p.lower(), p.upper() if len(p) <= 4 else p))
    return out


def norm_sub(raw: str) -> set[str]:
    out = set()
    for part in re.split(r"[;,]", raw or ""):
        p = part.strip()
        if not p or p.lower() == "nan":
            continue
        key = p.lower()
        out.add(SUB_ALIASES.get(key, p))
    return out


FENCE_RE = re.compile(r"```([^\n`]*)\n(.*?)```", re.S)


def extract_artifacts(title: str, body: str) -> dict[str, str]:
    """Best-effort: dump issue text as error log; peel code fences into files."""
    text = f"{title}\n\n{body or ''}".strip() + "\n"
    files = {"error_message.txt": text, "reproduce.sh": "# synthetic from GitHub issue body\n"}

    blocks: list[tuple[str, str]] = []
    for m in FENCE_RE.finditer(body or ""):
        lang = (m.group(1) or "").strip().lower()
        code = m.group(2).strip() + "\n"
        if len(code.strip()) < 8:
            continue
        blocks.append((lang, code))

    # Assign by language preference.
    used = set()

    def take(pred) -> str | None:
        for i, (lang, code) in enumerate(blocks):
            if i in used:
                continue
            if pred(lang, code):
                used.add(i)
                return code
        return None

    h = take(lambda lang, c: lang in {"c", "h", "cpp", "c++", "hpp"} or "struct " in c or "#include" in c)
    if h:
        files["input.h"] = h
    rs_in = take(lambda lang, c: lang in {"rust", "rs"} and ("pub " in c or "fn " in c or "struct " in c))
    if rs_in and "input.h" not in files:
        files["input.rs"] = rs_in
    gen = take(
        lambda lang, c: lang in {"rust", "rs"}
        and ("bindgen" in c.lower() or "extern " in c or "#[repr" in c or "pub type" in c)
    )
    if gen:
        files["generated_bindings.rs"] = gen
    elif rs_in and "input.rs" not in files:
        files["generated_bindings.rs"] = rs_in

    # leftover large rust/c blocks
    if "generated_bindings.rs" not in files:
        alt = take(lambda lang, c: lang in {"rust", "rs"} or "pub " in c)
        if alt:
            files["generated_bindings.rs"] = alt
    if "input.h" not in files and "input.rs" not in files:
        alt = take(lambda lang, c: True)
        if alt:
            if "fn " in alt or "pub " in alt:
                files["input.rs"] = alt
            else:
                files["input.h"] = alt

    # cbindgen-ish empty header placeholder if rust input present
    if "input.rs" in files and "generated_binding.h" not in files:
        files["generated_binding.h"] = "#include <stdint.h>\n"

    return files


def write_cases() -> list[dict]:
    bodies = {
        (x["tool"], str(x["number"])): x
        for x in json.loads((SRC / "extended_high_with_body.json").read_text(encoding="utf-8"))
    }
    cls = json.loads((SRC / "07_classified" / "extended_high_classified.json").read_text(encoding="utf-8"))

    if CASE_ROOT.exists():
        # clean old tree lightly
        for p in CASE_ROOT.rglob("*"):
            if p.is_file():
                p.unlink()
    LABEL_ROOT.mkdir(parents=True, exist_ok=True)
    CASE_ROOT.mkdir(parents=True, exist_ok=True)

    rows_by_tool: dict[str, list[dict]] = defaultdict(list)
    meta = []
    for c in cls:
        tool = c["tool"]
        cid = str(c["number"])
        b = bodies.get((tool, cid), {})
        files = extract_artifacts(c.get("title") or "", b.get("body") or "")
        case_dir = CASE_ROOT / tool / cid
        case_dir.mkdir(parents=True, exist_ok=True)
        for name, content in files.items():
            (case_dir / name).write_text(content, encoding="utf-8")

        high = c.get("cause_high_level") or ""
        sub = c.get("cause_subcategory") or ""
        if not c.get("defect_relevant", True):
            # keep labels empty for non-defects so they don't inflate labelled micro
            high, sub = "", ""
        rows_by_tool[tool].append(
            {
                "id": cid,
                "Status": c.get("state") or "",
                "Title": c.get("title") or "",
                "Issue Link": c.get("url") or "",
                "PR or Commit Link": "",
                "Trigger": ";".join(c.get("triggers") or [])
                if isinstance(c.get("triggers"), list)
                else (c.get("triggers") or ""),
                "Symptom": c.get("symptom") or "",
                "Cause (sub-category)": sub,
                "Cause (high-level)": high,
                "Fix Pattern": c.get("fix_pattern") or "",
            }
        )
        meta.append(
            {
                "tool": tool,
                "id": cid,
                "defect_relevant": bool(c.get("defect_relevant", True)),
                "title": c.get("title"),
                "gold_high": c.get("cause_high_level"),
                "gold_sub": c.get("cause_subcategory"),
                "files": sorted(files),
            }
        )

    for tool, rows in rows_by_tool.items():
        path = LABEL_ROOT / f"{tool}-labels.csv"
        with path.open("w", encoding="utf-8", newline="") as f:
            w = csv.DictWriter(
                f,
                fieldnames=[
                    "id",
                    "Status",
                    "Title",
                    "Issue Link",
                    "PR or Commit Link",
                    "Trigger",
                    "Symptom",
                    "Cause (sub-category)",
                    "Cause (high-level)",
                    "Fix Pattern",
                ],
            )
            w.writeheader()
            w.writerows(rows)
    return meta


def run_detector() -> dict:
    exe = DET / "target" / "release" / "mini_detector.exe"
    if not exe.exists():
        subprocess.check_call(["cargo", "build", "--release"], cwd=DET)
    cmd = [
        str(exe),
        "eval-it1-sub",
        "--testcase-root",
        str(CASE_ROOT),
        "--label-root",
        str(LABEL_ROOT),
        "--out",
        str(OUT_JSON),
    ]
    log = DET / "out" / "ext67_eval_log.txt"
    with log.open("w", encoding="utf-8") as lf:
        p = subprocess.run(cmd, cwd=DET, stdout=lf, stderr=subprocess.STDOUT, text=True)
    if p.returncode != 0:
        raise SystemExit(f"detector failed rc={p.returncode}; see {log}")
    return json.loads(OUT_JSON.read_text(encoding="utf-8"))


def micro(pairs: list[tuple[set[str], set[str]]]) -> dict:
    lab = pred = ok = 0
    for truth, guess in pairs:
        lab += len(truth)
        pred += len(guess)
        ok += len(truth & guess)
    return {
        "labelled": lab,
        "predicted": pred,
        "correct": ok,
        "recall": (ok / lab) if lab else 0.0,
        "precision": (ok / pred) if pred else 0.0,
    }


def quality_tier(files: list[str], case_dir: Path, gold_sub: str) -> tuple[str, bool]:
    """high = input + generated + error; medium = input + error; else low.

    gold_suspicious: gold says Panic but issue text says it does not panic.
    """
    fs = set(files)
    has_in = bool(fs & {"input.h", "input.rs", "input.hpp", "input"})
    has_gen = bool(fs & {"generated_bindings.rs", "generated_binding.h"})
    has_err = "error_message.txt" in fs
    if has_err and has_in and has_gen:
        tier = "high"
    elif has_err and has_in:
        tier = "medium"
    else:
        tier = "low"

    err = ""
    p = case_dir / "error_message.txt"
    if p.exists():
        err = p.read_text(encoding="utf-8", errors="ignore")
    gold_suspicious = bool(
        gold_sub
        and "panic" in gold_sub.lower()
        and re.search(r"(?i)does not panic|doesn't panic|do not panic", err)
    )
    return tier, gold_suspicious


def score_subset(relevant_rows: list[dict]) -> dict:
    hp = []
    sp = []
    for x in relevant_rows:
        gold_h = set(x["pred_high"]) - set(x["high_extra"]) | set(x["high_miss"])
        gold_s = set(x["pred_sub"]) - set(x["sub_extra"]) | set(x["sub_miss"])
        hp.append((gold_h, set(x["pred_high"])))
        sp.append((gold_s, set(x["pred_sub"])))
    return {
        "n": len(relevant_rows),
        "detected": sum(1 for x in relevant_rows if x["detected"]),
        "high": micro(hp),
        "sub": micro(sp),
        "high_miss_top": Counter(h for x in relevant_rows for h in x["high_miss"]).most_common(10),
        "high_extra_top": Counter(h for x in relevant_rows for h in x["high_extra"]).most_common(10),
        "sub_miss_top": Counter(h for x in relevant_rows for h in x["sub_miss"]).most_common(10),
        "sub_extra_top": Counter(h for x in relevant_rows for h in x["sub_extra"]).most_common(10),
    }


def main() -> None:
    meta = write_cases()
    report = run_detector()
    by_key = {(r["tool"], str(r["case_id"])): r for r in report["results"]}

    high_pairs = []
    sub_pairs = []
    rows = []
    for m in meta:
        r = by_key.get((m["tool"], m["id"]))
        if not r:
            continue
        gold_high = norm_high(m["gold_high"] or "") if m["defect_relevant"] else set()
        gold_sub = norm_sub(m["gold_sub"] or "") if m["defect_relevant"] else set()
        pred_high = set()
        for f in r.get("findings") or []:
            h = HIGH_ALIASES.get((f.get("taxonomy_hint") or "").lower())
            if h:
                pred_high.add(h)
            elif f.get("taxonomy_hint"):
                pred_high.add(f["taxonomy_hint"])
        pred_sub = set(r.get("predicted_sub_causes") or [])
        # normalize predicted subs
        pred_sub = {SUB_ALIASES.get(s.lower(), s) for s in pred_sub}

        tier, gold_suspicious = quality_tier(
            m.get("files") or [],
            CASE_ROOT / m["tool"] / m["id"],
            m.get("gold_sub") or "",
        )

        if m["defect_relevant"]:
            high_pairs.append((gold_high, pred_high))
            sub_pairs.append((gold_sub, pred_sub))

        rows.append(
            {
                **m,
                "quality_tier": tier,
                "gold_suspicious": gold_suspicious,
                "primary_eval": tier in {"high", "medium"} and not gold_suspicious,
                "pred_high": sorted(pred_high),
                "pred_sub": sorted(pred_sub),
                "high_extra": sorted(pred_high - gold_high) if m["defect_relevant"] else sorted(pred_high),
                "high_miss": sorted(gold_high - pred_high) if m["defect_relevant"] else [],
                "sub_extra": sorted(pred_sub - gold_sub) if m["defect_relevant"] else sorted(pred_sub),
                "sub_miss": sorted(gold_sub - pred_sub) if m["defect_relevant"] else [],
                "detected": bool(r.get("detected")),
            }
        )

    high_m = micro(high_pairs)
    sub_m = micro(sub_pairs)
    detected = sum(1 for x in rows if x["detected"])
    relevant = [x for x in rows if x["defect_relevant"]]
    primary = [x for x in relevant if x["primary_eval"]]
    weak = [x for x in relevant if not x["primary_eval"]]

    # confusion-ish tallies
    high_miss_c = Counter(h for x in relevant for h in x["high_miss"])
    high_extra_c = Counter(h for x in relevant for h in x["high_extra"])
    sub_miss_c = Counter(h for x in relevant for h in x["sub_miss"])
    sub_extra_c = Counter(h for x in relevant for h in x["sub_extra"])

    tier_counts = Counter(x["quality_tier"] for x in relevant)
    primary_score = score_subset(primary)
    weak_score = score_subset(weak)

    out = {
        "protocol": "synthetic offline: issue title+body as error_message.txt; code fences → input/generated when present",
        "cases_total": len(rows),
        "defect_relevant": len(relevant),
        "non_defect": len(rows) - len(relevant),
        "detected_all": detected,
        "detected_relevant": sum(1 for x in relevant if x["detected"]),
        "quality_tiers_relevant": dict(tier_counts),
        "primary_definition": "defect_relevant AND quality in {high,medium} AND NOT gold_suspicious",
        "primary": primary_score,
        "weak_only": weak_score,
        "high_level": high_m,
        "sub_cause": sub_m,
        "high_miss_top": high_miss_c.most_common(15),
        "high_extra_top": high_extra_c.most_common(15),
        "sub_miss_top": sub_miss_c.most_common(15),
        "sub_extra_top": sub_extra_c.most_common(15),
        "by_tool": {},
        "rows": rows,
    }
    for tool in sorted({x["tool"] for x in relevant}):
        subset = [x for x in relevant if x["tool"] == tool]
        primary_tool = [x for x in subset if x["primary_eval"]]
        out["by_tool"][tool] = {
            **score_subset(subset),
            "primary": score_subset(primary_tool),
        }

    OUT_REPORT.write_text(json.dumps(out, ensure_ascii=False, indent=2), encoding="utf-8")

    print("=== extended_high 67 (synthetic offline) ===")
    print(f"cases={out['cases_total']} relevant={out['defect_relevant']} non_defect={out['non_defect']}")
    print(f"detected relevant={out['detected_relevant']}/{out['defect_relevant']}")
    print(f"quality tiers (relevant): {dict(tier_counts)}")
    print(
        "ALL  HIGH: labelled={labelled} predicted={predicted} correct={correct} R={recall:.3f} P={precision:.3f}".format(
            **high_m
        )
    )
    print(
        "ALL  SUB : labelled={labelled} predicted={predicted} correct={correct} R={recall:.3f} P={precision:.3f}".format(
            **sub_m
        )
    )
    ph, ps = primary_score["high"], primary_score["sub"]
    print(
        f"PRIMARY n={primary_score['n']} HIGH R={ph['recall']:.3f} P={ph['precision']:.3f} "
        f"SUB R={ps['recall']:.3f} P={ps['precision']:.3f}"
    )
    wh, ws = weak_score["high"], weak_score["sub"]
    print(
        f"WEAK    n={weak_score['n']} HIGH R={wh['recall']:.3f} P={wh['precision']:.3f} "
        f"SUB R={ws['recall']:.3f} P={ws['precision']:.3f}"
    )
    print("-- by tool --")
    for tool, s in out["by_tool"].items():
        print(
            f"  {tool}: n={s['n']} det={s['detected']} "
            f"high R={s['high']['recall']:.3f} P={s['high']['precision']:.3f} "
            f"sub R={s['sub']['recall']:.3f} P={s['sub']['precision']:.3f} "
            f"| primary n={s['primary']['n']} "
            f"R={s['primary']['high']['recall']:.3f} P={s['primary']['high']['precision']:.3f}"
        )
    print("-- high misses --", out["high_miss_top"][:8])
    print("-- high extras --", out["high_extra_top"][:8])
    print("-- sub misses --", out["sub_miss_top"][:8])
    print("-- sub extras --", out["sub_extra_top"][:8])
    print("report:", OUT_REPORT)


if __name__ == "__main__":
    main()
