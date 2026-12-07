"""Split the full IT1 eval into the original 257 cases and the 63 scaffolds."""

import csv
import json
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPORT = ROOT / "mini_detector" / "out" / "it1_sub_all.json"
TESTCASES = ROOT / "paper_resources" / "IT1" / "testcases"
OUT = ROOT / "mini_detector" / "out"

NORM = {
    "panic": "Panic",
    "sigsegv": "SIGSEGV",
    "segmentation fault": "SIGSEGV",
    "size mismatch": "Size Mismatch",
    "alignment mismatch": "Alignment Mismatch",
    "offset mismatch": "Offset Mismatch",
    "invalid identifier": "Invalid Identifier",
    "incorrect identifier": "Incorrect Identifier",
    "incorrect  identifier": "Incorrect Identifier",
    "incorrect namespace": "Incorrect Namespace",
    "incorrect declaration order": "Incorrect Declaration Order",
    "missing macro guards": "Missing Macro Guards",
    "missing macro guard": "Missing Macro Guards",
    "attribute handling error": "Attribute Handling Error",
    "lifetime handling error": "Lifetime Handling Error",
    "missing import statement": "Missing Import Statement",
    "missing import": "Missing Import Statement",
    "crate/module parsing failure": "Crate/Module Parsing Failure",
    "crate module parsing failure": "Crate/Module Parsing Failure",
    "duplicated const qualifier": "Duplicated Const Qualifier",
    "duplicate const qualifier": "Duplicated Const Qualifier",
    "invalid shim function": "Invalid Shim Function",
    "misgenerated shim function": "Invalid Shim Function",
    "duplicate definition": "Duplicate Definition",
    "duplicated definition": "Duplicate Definition",
    "missing type definition": "Missing Type Definition",
    "missing function definition": "Missing Function Definition",
    "missing generic argument": "Missing Generic Argument",
    "missing wrapper": "Missing Wrapper",
    "missing attribute": "Missing Attribute",
    "missing constant definition": "Missing Constant Definition",
    "alias cycle": "Alias Cycle",
    "name shadowing error": "Name Shadowing Error",
    "incorrect function signature": "Incorrect Function Signature",
    "incorrect data type": "Incorrect Data Type",
    "incorrect mutability": "Incorrect Mutability",
    "incorrect link name": "Incorrect Link Name",
    "incorrect constant value": "Incorrect Constant Value",
    "misbehaving configuration option": "Misbehaving Configuration Option",
    "wrong derived trait": "Wrong Derived Trait",
    "wrong derived traits": "Wrong Derived Trait",
    "missing derived traits": "Missing Derived Trait",
    "missing derived trait": "Missing Derived Trait",
    "missing lifetime bound": "Missing Lifetime Bound",
    "missing lifetime bounds": "Missing Lifetime Bound",
    "unexpected  warning": "Unexpected Warning",
    "unexpected warning": "Unexpected Warning",
    "incorrect import path": "Incorrect Import Path",
    "infinite loop/recursion": "Infinite Loop/Recursion",
    "infinite loop / recursion": "Infinite Loop/Recursion",
    "slow": "Slow Execution",
    "slow execution": "Slow Execution",
    "platform compatibility issue": "Platform Compatibility Issue",
    "platform": "Platform Compatibility Issue",
    "version compatibility issue": "Version Compatibility Issue",
    "version": "Version Compatibility Issue",
    "target compatibility issue": "Target Compatibility Issue",
    "target": "Target Compatibility Issue",
    "incorrect comment": "Incorrect Comment",
    "incorrect comments": "Incorrect Comment",
    "unsafe ffi": "Unsafe FFI",
    "unused type parameter": "Unused Type Parameter",
    "overflow error": "Overflow Error",
    "overflow": "Overflow Error",
    "missing alias definition": "Missing Alias Definition",
    "missing alias": "Missing Alias Definition",
    "packed and aligned attribute conflict issue": "Packed and Aligned Attribute Conflict",
    "packed and aligned attribute conflict": "Packed and Aligned Attribute Conflict",
}

IMPLEMENTED = [
    "Panic",
    "SIGSEGV",
    "Size Mismatch",
    "Alignment Mismatch",
    "Offset Mismatch",
    "Invalid Identifier",
    "Duplicate Definition",
    "Missing Type Definition",
    "Missing Function Definition",
    "Alias Cycle",
    "Name Shadowing Error",
    "Packed and Aligned Attribute Conflict",
    "Missing Derived Trait",
    "Wrong Derived Trait",
    "Missing Lifetime Bound",
    "Incorrect Function Signature",
    "Incorrect Data Type",
    "Incorrect Mutability",
    "Incorrect Link Name",
    "Incorrect Constant Value",
    "Missing Generic Argument",
    "Missing Wrapper",
    "Missing Attribute",
    "Missing Constant Definition",
    "Misbehaving Configuration Option",
    "Platform Compatibility Issue",
    "Version Compatibility Issue",
    "Target Compatibility Issue",
    "Incorrect Comment",
    "Unsafe FFI",
    "Unexpected Warning",
    "Overflow Error",
    "Unused Type Parameter",
    "Incorrect Import Path",
    "Infinite Loop/Recursion",
    "Slow Execution",
    "Missing Alias Definition",
    "Incorrect Identifier",
    "Incorrect Namespace",
    "Incorrect Declaration Order",
    "Missing Macro Guards",
    "Attribute Handling Error",
    "Lifetime Handling Error",
    "Missing Import Statement",
    "Crate/Module Parsing Failure",
    "Duplicated Const Qualifier",
    "Invalid Shim Function",
]


def norm(raw: str) -> str:
    text = (raw or "").strip()
    if not text or text.lower() == "nan":
        return ""
    return NORM.get(text.lower(), text)


def split_sub(raw: str) -> list[str]:
    return [part for part in (norm(piece) for piece in (raw or "").replace(";", ",").split(",")) if part]


def ratio(num: int, den: int) -> float:
    return 0.0 if den == 0 else num / den


def has_label(row: dict) -> bool:
    text = (row.get("label_cause_sub") or "").strip()
    return bool(text) and text.lower() != "nan"


def score(results: list[dict]) -> dict:
    rows = []
    micro_correct = micro_predicted = micro_labelled = 0
    for name in IMPLEMENTED:
        labelled = predicted = correct = 0
        for row in results:
            truth = split_sub(row.get("label_cause_sub") or "")
            has_truth = name in truth
            has_pred = name in (row.get("predicted_sub_causes") or [])
            if has_truth:
                labelled += 1
                micro_labelled += 1
            if has_pred:
                predicted += 1
                micro_predicted += 1
            if has_truth and has_pred:
                correct += 1
                micro_correct += 1
        if labelled or predicted:
            rows.append(
                {
                    "sub_cause": name,
                    "labelled_cases": labelled,
                    "predicted_cases": predicted,
                    "correct_cases": correct,
                    "recall": ratio(correct, labelled),
                    "precision": ratio(correct, predicted),
                }
            )
    return {
        "protocol": "blind: predict sub_cause_hint without reading Cause labels; compare afterward",
        "cases_total": len(results),
        "micro_labelled": micro_labelled,
        "micro_predicted": micro_predicted,
        "micro_correct": micro_correct,
        "micro_recall": ratio(micro_correct, micro_labelled),
        "micro_precision": ratio(micro_correct, micro_predicted),
        "by_sub_cause": rows,
    }


def signals(results: list[dict]) -> dict:
    counts: Counter[str] = Counter()
    for row in results:
        for finding in row.get("findings") or []:
            counts[finding.get("signal", "")] += 1
    return dict(counts)


def coverage(results: list[dict]) -> dict:
    by: dict[str, list[int]] = defaultdict(lambda: [0, 0, 0])
    for row in results:
        slot = by[row["tool"]]
        slot[0] += 1
        if row.get("detected"):
            slot[1] += 1
        if has_label(row):
            slot[2] += 1
    return {
        tool: {"dirs": slot[0], "detected": slot[1], "with_sub_label": slot[2]}
        for tool, slot in sorted(by.items())
    }


def case_stats(results: list[dict]) -> dict:
    labelled = [row for row in results if has_label(row)]
    unlabelled = [row for row in results if not has_label(row)]
    sub_match = sum(1 for row in labelled if row.get("matched_sub_causes"))
    return {
        "labelled": len(labelled),
        "labelled_detected": sum(1 for row in labelled if row.get("detected")),
        "labelled_sub_match": sub_match,
        "labelled_detect_wrong_sub": sum(
            1 for row in labelled if row.get("detected") and not row.get("matched_sub_causes")
        ),
        "labelled_miss": sum(1 for row in labelled if not row.get("detected")),
        "unlabelled": len(unlabelled),
        "unlabelled_detected": sum(1 for row in unlabelled if row.get("detected")),
        "case_sub_recall": ratio(sub_match, len(labelled)),
    }


def emit(name: str, subset: str, report: dict, results: list[dict]) -> dict:
    evaluation = score(results)
    document = {
        "mode": report["mode"],
        "subset": subset,
        "cases_total": len(results),
        "cases_with_findings": sum(1 for row in results if row.get("detected")),
        "checkers_run": report["checkers_run"],
        "coverage": coverage(results),
        "case_stats": case_stats(results),
        "by_signal": signals(results),
        "eval": evaluation,
        "results": results,
    }
    (OUT / f"{name}.json").write_text(
        json.dumps(document, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    with (OUT / f"{name}.csv").open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(
            [
                "tool",
                "case_id",
                "detected",
                "signals",
                "predicted_sub_causes",
                "label_cause_sub",
                "matched_sub_causes",
                "label_cause_high",
                "is_pass",
            ]
        )
        for row in results:
            writer.writerow(
                [
                    row["tool"],
                    row["case_id"],
                    "1" if row.get("detected") else "0",
                    ";".join(finding.get("signal", "") for finding in (row.get("findings") or [])),
                    ";".join(row.get("predicted_sub_causes") or []),
                    row.get("label_cause_sub") or "",
                    ";".join(row.get("matched_sub_causes") or []),
                    row.get("label_cause_high") or "",
                    "1" if row.get("is_pass") else "0",
                ]
            )
    return document


def main() -> None:
    report = json.loads(REPORT.read_text(encoding="utf-8"))
    scaffold = {
        (path.parent.parent.name, path.parent.name) for path in TESTCASES.rglob("_scaffold.json")
    }

    def key(row: dict) -> tuple[str, str]:
        return (row["tool"], row["case_id"])

    extra = [row for row in report["results"] if key(row) in scaffold]
    paper = [row for row in report["results"] if key(row) not in scaffold]
    print(f"scaffold_files {len(scaffold)}")
    print(f"extra {len(extra)} paper {len(paper)} all {len(report['results'])}")

    full = score(report["results"])
    print(
        "FULL",
        full["micro_labelled"],
        full["micro_predicted"],
        full["micro_correct"],
        round(full["micro_recall"], 3),
        round(full["micro_precision"], 3),
    )

    for name, subset, results in (
        ("it1_sub_paper257", "paper257", paper),
        ("it1_sub_extra63", "extra63", extra),
    ):
        document = emit(name, subset, report, results)
        evaluation = document["eval"]
        print("---", name)
        print("coverage", document["coverage"])
        print("case", document["case_stats"])
        print(
            "micro",
            evaluation["micro_labelled"],
            evaluation["micro_predicted"],
            evaluation["micro_correct"],
            round(evaluation["micro_recall"], 3),
            round(evaluation["micro_precision"], 3),
        )
        for row in evaluation["by_sub_cause"]:
            print(
                f"  {row['sub_cause'][:40]:40} n={row['labelled_cases']:<3} "
                f"pred={row['predicted_cases']:<3} ok={row['correct_cases']:<3} "
                f"R={row['recall']:.3f} P={row['precision']:.3f}"
            )

    lines = []
    for tool in ("bindgen", "cbindgen", "cxx"):
        ids = sorted(
            (row["case_id"] for row in extra if row["tool"] == tool),
            key=lambda value: int(value) if str(value).isdigit() else value,
        )
        lines.append(f"{tool} ({len(ids)}): " + ",".join(ids))
    (OUT / "it1_extra63_ids.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
