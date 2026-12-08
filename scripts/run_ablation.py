"""Run paper253 under full / no_adjudicate / no_case_tuned and compare micro R/P."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

DET = Path(__file__).resolve().parents[1]
EXE = DET / "target" / "release" / "mini_detector.exe"
OUT = DET / "out" / "ablation"


def run(mode: str) -> dict:
    OUT.mkdir(parents=True, exist_ok=True)
    out_json = OUT / f"paper253_{mode}.json"
    log = OUT / f"paper253_{mode}.log"
    env = os.environ.copy()
    if mode == "full":
        env.pop("MINI_ABLATION", None)
    else:
        env["MINI_ABLATION"] = mode
    with log.open("w", encoding="utf-8") as lf:
        p = subprocess.run(
            [str(EXE), "eval-it1-sub", "--out", str(out_json)],
            cwd=DET,
            env=env,
            stdout=lf,
            stderr=subprocess.STDOUT,
            text=True,
        )
    if p.returncode != 0:
        raise SystemExit(f"{mode} failed rc={p.returncode}; see {log}")
    d = json.loads(out_json.read_text(encoding="utf-8"))
    e = d["eval"]
    return {
        "mode": mode,
        "cases": d["cases_total"],
        "labelled": e["micro_labelled"],
        "predicted": e["micro_predicted"],
        "correct": e["micro_correct"],
        "recall": e["micro_recall"],
        "precision": e["micro_precision"],
    }


def main() -> None:
    if not EXE.exists():
        subprocess.check_call(["cargo", "build", "--release"], cwd=DET)

    modes = ["full", "no_adjudicate", "no_case_tuned"]
    rows = [run(m) for m in modes]
    base = rows[0]
    summary = []
    for r in rows:
        summary.append(
            {
                **r,
                "dR": r["recall"] - base["recall"],
                "dP": r["precision"] - base["precision"],
                "extra_pred": r["predicted"] - r["correct"],
                "miss": r["labelled"] - r["correct"],
            }
        )

    out_path = OUT / "summary.json"
    out_path.write_text(json.dumps(summary, indent=2), encoding="utf-8")

    print("=== paper253 ablation ===")
    print(f"{'mode':<16} {'R':>7} {'P':>7} {'ok':>5} {'lab':>5} {'pred':>5} {'dR':>8} {'dP':>8}")
    for s in summary:
        print(
            f"{s['mode']:<16} {s['recall']:7.3f} {s['precision']:7.3f} "
            f"{s['correct']:5d} {s['labelled']:5d} {s['predicted']:5d} "
            f"{s['dR']:+8.3f} {s['dP']:+8.3f}"
        )
    print("saved", out_path)


if __name__ == "__main__":
    main()
