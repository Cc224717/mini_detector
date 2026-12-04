#!/usr/bin/env python3
"""Blind detection then compare to labels (labels unused during prediction)."""

from __future__ import annotations

import csv
import json
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LABEL_ROOT = ROOT / "paper_resources" / "IT1" / "labelling_bugs"
OUT = Path(__file__).resolve().parents[1] / "out"


def load_labels():
    labels = {}
    for tool in ("bindgen", "cbindgen", "cxx"):
        with open(LABEL_ROOT / f"{tool}-labels.csv", encoding="utf-8-sig", newline="") as f:
            for row in csv.DictReader(f):
                cid = (row.get("id") or "").strip()
                if not cid:
                    continue
                labels[(tool, cid)] = {
                    "cause": (row.get("Cause (high-level)") or "").strip(),
                    "symptom": (row.get("Symptom") or "").strip(),
                }
    return labels


def tokens(s: str) -> list[str]:
    return [x.strip() for x in s.replace(";", ",").split(",") if x.strip()]


def predict(findings):
    preds = set()
    for f in findings:
        s = f["signal"]
        if s.startswith("tre."):
            preds.add("TRE")
        elif s.startswith("mem."):
            preds.add("MEM")
        elif s.startswith("compile."):
            preds.add("COMPILE")
        elif s.startswith("diff."):
            preds.add("DIFF")
    return preds


def cause_correct(preds, cause: str) -> bool:
    cset = set(tokens(cause))
    return bool(preds & cset & {"TRE", "MEM"})


def compile_plausible(preds, symptom: str, cause: str) -> bool:
    if "COMPILE" not in preds:
        return False
    if "Compilation Error" in symptom:
        return True
    return bool(set(tokens(cause)) & {"IDRE", "DTE", "INC", "UFC"})


def evaluate(path: Path, name: str, labels: dict) -> dict:
    rep = json.loads(path.read_text(encoding="utf-8"))
    results = {(r["tool"], r["case_id"]): r for r in rep["results"]}
    n = len(labels)
    have = fired = strong_pred = strong_correct = 0
    compile_fired = compile_ok = any_useful = 0
    by_true = defaultdict(lambda: {"n": 0, "fired": 0, "strong_ok": 0, "compile_ok": 0})

    for key, info in labels.items():
        r = results.get(key)
        if not r:
            continue
        have += 1
        preds = predict(r["findings"])
        useful = preds - {"DIFF"}
        if useful:
            fired += 1
        if preds & {"TRE", "MEM"}:
            strong_pred += 1
        sc = cause_correct(preds, info["cause"])
        if sc:
            strong_correct += 1
        cok = False
        if "COMPILE" in preds:
            compile_fired += 1
            cok = compile_plausible(preds, info["symptom"], info["cause"])
            if cok:
                compile_ok += 1
        if sc or cok:
            any_useful += 1

        for t in tokens(info["cause"]) or ["UNLABELED"]:
            by_true[t]["n"] += 1
            if useful:
                by_true[t]["fired"] += 1
            if sc and t in preds:
                by_true[t]["strong_ok"] += 1
            if cok:
                by_true[t]["compile_ok"] += 1

    print(f"==== {name} ====")
    print(f"labelled={n} with_case={have} no_case={n - have}")
    print(
        f"blind_fired={fired} ({100 * fired / n:.1f}% of 320, {100 * fired / have:.1f}% of available)"
    )
    print(f"strong_TRE/MEM_pred={strong_pred}")
    print(
        f"strong_correct={strong_correct} ({100 * strong_correct / n:.1f}% of 320, "
        f"{100 * strong_correct / have:.1f}% of available)"
    )
    print(f"compile_fired={compile_fired} compile_plausible={compile_ok}")
    print(
        f"useful_correct(strong|compile)={any_useful} "
        f"({100 * any_useful / n:.1f}% of 320, {100 * any_useful / have:.1f}% of available)"
    )
    if strong_pred:
        print(f"precision_strong={strong_correct / strong_pred:.3f}")
    print("-- by true cause (available cases) --")
    for t, s in sorted(by_true.items(), key=lambda x: -x[1]["n"]):
        print(
            f"  {t:10} n={s['n']:3} fired={s['fired']:3} "
            f"strong_ok={s['strong_ok']:3} compile_ok={s['compile_ok']:3}"
        )
    return {
        "have": have,
        "fired": fired,
        "strong_correct": strong_correct,
        "compile_ok": compile_ok,
        "any_useful": any_useful,
        "strong_pred": strong_pred,
    }


def main():
    labels = load_labels()
    evaluate(OUT / "blind_strong.json", "BLIND tre+compile+layout (no label leak, no diff)", labels)

    rep = json.loads((OUT / "blind_with_diff.json").read_text(encoding="utf-8"))
    results = {(r["tool"], r["case_id"]): r for r in rep["results"]}
    diff_only = 0
    diff_ufo = 0
    for key, info in labels.items():
        r = results.get(key)
        if not r:
            continue
        preds = predict(r["findings"])
        if "DIFF" in preds and not (preds - {"DIFF"}):
            diff_only += 1
            if set(tokens(info["cause"])) & {"UFC", "INC"}:
                diff_ufo += 1
    print(f"diff_only_extra_cases={diff_only} of_which_UFC_or_INC={diff_ufo}")


if __name__ == "__main__":
    main()
