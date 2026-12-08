mod ablation;
mod adjudicate;
mod checkers;
mod config;
mod diffutil;
mod discover;
mod eval;
mod labels;
mod models;
mod pipeline;
mod taxonomy;
mod tools;

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use csv::Writer;

use crate::checkers::list_checker_names;
use crate::config::{load_config, Config};
use crate::models::Report;
use crate::pipeline::{run_pipeline, PipelineOpts};

#[derive(Debug, Parser)]
#[command(
    name = "mini_detector",
    about = "IT1 interop-tool bug detector (unified engine + per-tool adapters)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Generic scan (configurable checkers)
    Scan {
        #[arg(long)]
        testcase_root: Option<PathBuf>,
        #[arg(long)]
        label_root: Option<PathBuf>,
        #[arg(long, value_parser = ["bindgen", "cbindgen", "cxx"])]
        tool: Vec<String>,
        #[arg(long, default_value = "")]
        ids: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        live: bool,
        #[arg(long)]
        blind: bool,
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long, default_value = "")]
        checkers: String,
        #[arg(long, default_value = "out/report.json")]
        out: PathBuf,
    },

    /// Bindgen high-level TRE+MEM blind eval
    #[command(name = "eval-bindgen")]
    EvalBindgen {
        #[arg(long)]
        testcase_root: Option<PathBuf>,
        #[arg(long)]
        label_root: Option<PathBuf>,
        #[arg(long, default_value = "")]
        ids: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        live: bool,
        #[arg(long, default_value = "out/bindgen_tre_mem.json")]
        out: PathBuf,
    },

    /// Bindgen fine-grained sub-cause batch 1 (blind)
    #[command(name = "eval-bindgen-sub")]
    EvalBindgenSub {
        #[arg(long)]
        testcase_root: Option<PathBuf>,
        #[arg(long)]
        label_root: Option<PathBuf>,
        #[arg(long, default_value = "")]
        ids: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        live: bool,
        #[arg(long, default_value = "out/bindgen_sub_batch1.json")]
        out: PathBuf,
    },

    /// All local IT1 tools (bindgen+cbindgen+cxx) fine-grained blind sub-cause eval
    #[command(name = "eval-it1-sub")]
    EvalIt1Sub {
        #[arg(long)]
        testcase_root: Option<PathBuf>,
        #[arg(long)]
        label_root: Option<PathBuf>,
        #[arg(long, default_value = "")]
        ids: String,
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long)]
        live: bool,
        #[arg(long, value_parser = ["bindgen", "cbindgen", "cxx"])]
        tool: Vec<String>,
        #[arg(long, default_value = "out/it1_sub_all.json")]
        out: PathBuf,
    },

    /// List checker plugin names
    #[command(name = "list-checkers")]
    ListCheckers,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::ListCheckers => {
            for name in list_checker_names() {
                println!("{name}");
            }
            Ok(())
        }
        Commands::Scan {
            testcase_root,
            label_root,
            tool,
            ids,
            limit,
            live,
            blind,
            config,
            checkers,
            out,
        } => {
            let mut cfg = load_config(config.as_deref());
            if let Some(p) = testcase_root {
                cfg.testcase_root = Some(p);
            }
            if let Some(p) = label_root {
                cfg.label_root = Some(p);
            }
            if live {
                cfg.live = true;
            }
            let ids = split_csv(&ids);
            let checker_names = split_csv(&checkers);
            let tools = if tool.is_empty() {
                None
            } else {
                Some(tool.as_slice())
            };
            let report = run_pipeline(PipelineOpts {
                cfg,
                tools,
                ids: nonempty_slice(&ids),
                limit,
                checker_names: nonempty_slice(&checker_names),
                blind,
                blind_tre_mem_eval: false,
                blind_sub_cause_eval: false,
            })?;
            emit_report(&report, &out)
        }
        Commands::EvalBindgen {
            testcase_root,
            label_root,
            ids,
            limit,
            live,
            out,
        } => {
            let mut cfg = Config::bindgen_tre_mem_profile();
            if let Some(p) = testcase_root {
                cfg.testcase_root = Some(p);
            }
            if let Some(p) = label_root {
                cfg.label_root = Some(p);
            }
            cfg.live = live;
            let ids = split_csv(&ids);
            let tools = vec!["bindgen".to_string()];
            let report = run_pipeline(PipelineOpts {
                cfg,
                tools: Some(tools.as_slice()),
                ids: nonempty_slice(&ids),
                limit,
                checker_names: None,
                blind: true,
                blind_tre_mem_eval: true,
                blind_sub_cause_eval: false,
            })?;
            print_bindgen_eval(&report);
            emit_report(&report, &out)
        }
        Commands::EvalBindgenSub {
            testcase_root,
            label_root,
            ids,
            limit,
            live,
            out,
        } => {
            let mut cfg = Config::bindgen_sub_cause_batch1_profile();
            if let Some(p) = testcase_root {
                cfg.testcase_root = Some(p);
            }
            if let Some(p) = label_root {
                cfg.label_root = Some(p);
            }
            cfg.live = live;
            let ids = split_csv(&ids);
            let tools = vec!["bindgen".to_string()];
            let report = run_pipeline(PipelineOpts {
                cfg,
                tools: Some(tools.as_slice()),
                ids: nonempty_slice(&ids),
                limit,
                checker_names: None,
                blind: true,
                blind_tre_mem_eval: false,
                blind_sub_cause_eval: true,
            })?;
            print_sub_eval(&report);
            emit_report(&report, &out)
        }
        Commands::EvalIt1Sub {
            testcase_root,
            label_root,
            ids,
            limit,
            live,
            tool,
            out,
        } => {
            let mut cfg = Config::bindgen_sub_cause_batch1_profile();
            if let Some(p) = testcase_root {
                cfg.testcase_root = Some(p);
            }
            if let Some(p) = label_root {
                cfg.label_root = Some(p);
            }
            cfg.live = live;
            let ids = split_csv(&ids);
            let tools = if tool.is_empty() {
                vec![
                    "bindgen".to_string(),
                    "cbindgen".to_string(),
                    "cxx".to_string(),
                ]
            } else {
                tool
            };
            let report = run_pipeline(PipelineOpts {
                cfg,
                tools: Some(tools.as_slice()),
                ids: nonempty_slice(&ids),
                limit,
                checker_names: None,
                blind: true,
                blind_tre_mem_eval: false,
                blind_sub_cause_eval: true,
            })?;
            print_sub_eval(&report);
            print_it1_coverage(&report);
            emit_report(&report, &out)
        }
    }
}

fn split_csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect()
}

fn nonempty_slice(v: &[String]) -> Option<&[String]> {
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

fn emit_report(report: &Report, out: &PathBuf) -> Result<()> {
    print_summary(report);
    write_json(report, out)?;
    let csv_path = out.with_extension("csv");
    write_csv(report, &csv_path)?;
    println!("{}", "-".repeat(72));
    println!("wrote {}", out.display());
    println!("wrote {}", csv_path.display());
    Ok(())
}

fn print_bindgen_eval(report: &Report) {
    println!("=== bindgen blind TRE+MEM eval ===");
    println!("protocol: detect without Cause labels; compare afterward");
    println!("checkers: {}", report.checkers_run.join(","));
    if let Some(eval) = &report.eval {
        if let Ok(v) = serde_json::from_value::<crate::eval::BlindTreMemEval>(eval.clone()) {
            println!("cases={} labelled={}", v.cases_total, v.labelled_cases);
            println!(
                "TRE: labelled={} predicted={} correct={} recall={:.3} precision={:.3}",
                v.tre_labelled, v.tre_predicted, v.tre_correct, v.tre_recall, v.tre_precision
            );
            println!(
                "MEM: labelled={} predicted={} correct={} recall={:.3} precision={:.3}",
                v.mem_labelled, v.mem_predicted, v.mem_correct, v.mem_recall, v.mem_precision
            );
            println!(
                "STRONG: predicted={} correct={} precision={:.3} pass_with_strong={}",
                v.strong_predicted, v.strong_correct, v.strong_precision, v.pass_with_strong
            );
        }
    }
    println!("{}", "-".repeat(72));
}

fn print_sub_eval(report: &Report) {
    let tools: Vec<String> = {
        let mut t: Vec<String> = report
            .results
            .iter()
            .map(|r| r.tool.clone())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        if t.is_empty() {
            t.push("bindgen".into());
        }
        t
    };
    println!(
        "=== IT1 blind SUB-CAUSE eval ({}) ===",
        tools.join("+")
    );
    println!("checkers: {}", report.checkers_run.join(","));
    if let Some(eval) = &report.eval {
        if let Ok(v) = serde_json::from_value::<crate::eval::BlindSubCauseEval>(eval.clone()) {
            println!(
                "micro: labelled={} predicted={} correct={} recall={:.3} precision={:.3}",
                v.micro_labelled,
                v.micro_predicted,
                v.micro_correct,
                v.micro_recall,
                v.micro_precision
            );
            for row in &v.by_sub_cause {
                if row.labelled_cases == 0 && row.predicted_cases == 0 {
                    continue;
                }
                println!(
                    "  {:28} n={:<3} pred={:<3} ok={:<3} recall={:.3} prec={:.3}",
                    row.sub_cause,
                    row.labelled_cases,
                    row.predicted_cases,
                    row.correct_cases,
                    row.recall,
                    row.precision
                );
            }
        }
    }
    println!("{}", "-".repeat(72));
}

fn print_it1_coverage(report: &Report) {
    use std::collections::BTreeMap;
    let mut by_tool: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    // (total, with_findings, with_sub_label)
    for r in &report.results {
        let e = by_tool.entry(r.tool.clone()).or_insert((0, 0, 0));
        e.0 += 1;
        if r.detected {
            e.1 += 1;
        }
        let lab = r.label_cause_sub.trim();
        if !lab.is_empty() && !lab.eq_ignore_ascii_case("nan") {
            e.2 += 1;
        }
    }
    println!("=== coverage by tool ===");
    let mut tot = (0usize, 0usize, 0usize);
    for (tool, (n, hit, lab)) in &by_tool {
        println!("  {tool}: dirs={n} detected={hit} with_sub_label={lab}");
        tot.0 += n;
        tot.1 += *hit;
        tot.2 += *lab;
    }
    println!(
        "  ALL: dirs={} detected={} with_sub_label={}",
        tot.0, tot.1, tot.2
    );
    println!("{}", "-".repeat(72));
}

fn print_summary(report: &Report) {
    println!(
        "mode={}  cases={}  with_findings={}",
        report.mode, report.cases_total, report.cases_with_findings
    );
    println!("checkers: {}", report.checkers_run.join(","));
    if !report.by_signal.is_empty() {
        println!("signals:");
        let mut items: Vec<_> = report.by_signal.iter().collect();
        items.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        for (sig, n) in items {
            println!("  {sig}: {n}");
        }
    }
    println!("{}", "-".repeat(72));
    for r in &report.results {
        let mark = if r.detected { "HIT " } else { "miss" };
        let label = if r.label_cause_sub.is_empty() {
            r.label_cause_high.as_str()
        } else {
            r.label_cause_sub.as_str()
        };
        let pred = if r.predicted_sub_causes.is_empty() {
            "-".to_string()
        } else {
            r.predicted_sub_causes.join(",")
        };
        let matched = if r.matched_sub_causes.is_empty() {
            "-".to_string()
        } else {
            r.matched_sub_causes.join(",")
        };
        println!(
            "[{mark}] {}/{:<8} sub_label={:<28} pred={:<28} match={matched}",
            r.tool, r.case_id, label, pred
        );
        for f in &r.findings {
            let sub = if f.sub_cause_hint.is_empty() {
                ""
            } else {
                f.sub_cause_hint.as_str()
            };
            println!(
                "         - {} ({}) [{}]: {}",
                f.signal, f.severity, sub, f.summary
            );
        }
    }
}

fn write_json(report: &Report, path: &PathBuf) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(report)?;
    fs::write(path, text).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

fn write_csv(report: &Report, path: &PathBuf) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut wtr = Writer::from_path(path).with_context(|| format!("write {}", path.display()))?;
    wtr.write_record([
        "tool",
        "case_id",
        "detected",
        "signals",
        "predicted_sub_causes",
        "label_cause_sub",
        "matched_sub_causes",
        "label_cause_high",
        "is_pass",
    ])?;
    for r in &report.results {
        let signals = r
            .findings
            .iter()
            .map(|f| f.signal.as_str())
            .collect::<Vec<_>>()
            .join(";");
        let pred = r.predicted_sub_causes.join(";");
        let matched = r.matched_sub_causes.join(";");
        wtr.write_record([
            r.tool.as_str(),
            r.case_id.as_str(),
            if r.detected { "1" } else { "0" },
            signals.as_str(),
            pred.as_str(),
            r.label_cause_sub.as_str(),
            matched.as_str(),
            r.label_cause_high.as_str(),
            if r.is_pass { "1" } else { "0" },
        ])?;
    }
    wtr.flush()?;
    let _ = File::options().append(true).open(path)?.flush();
    Ok(())
}
