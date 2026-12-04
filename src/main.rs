mod checkers;
mod config;
mod discover;
mod eval;
mod labels;
mod models;
mod pipeline;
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

    /// Bindgen-first closed loop: blind TRE+MEM only, score after detection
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
        /// Try live reproduce via bindgen adapter (needs bash + bindgen CLI)
        #[arg(long)]
        live: bool,
        #[arg(long, default_value = "out/bindgen_tre_mem.json")]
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
                checker_names: None, // taken from profile flags in cfg.checkers
                blind: true,
                blind_tre_mem_eval: true,
            })?;
            print_bindgen_eval(&report);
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
            println!(
                "cases={} labelled={}",
                v.cases_total, v.labelled_cases
            );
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
        } else {
            println!("eval: {eval}");
        }
    }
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
    if let Some(eval) = &report.eval {
        // Avoid dumping huge JSON twice for eval-bindgen (already pretty-printed).
        if report.mode.starts_with("blind") {
            // detailed metrics already printed
        } else {
            println!("eval: {eval}");
        }
    }
    println!("{}", "-".repeat(72));
    for r in &report.results {
        let mark = if r.detected { "HIT " } else { "miss" };
        let label = if r.label_cause_high.is_empty() {
            "?"
        } else {
            r.label_cause_high.as_str()
        };
        let matched = if r.matched_taxonomy.is_empty() {
            "-".to_string()
        } else {
            r.matched_taxonomy.join(",")
        };
        println!(
            "[{mark}] {}/{:<8} label={:<12} match={matched}",
            r.tool, r.case_id, label
        );
        for f in &r.findings {
            println!("         - {} ({}): {}", f.signal, f.severity, f.summary);
            if !f.evidence.is_empty() {
                let ev = f.evidence.replace('\n', " | ");
                let short: String = ev.chars().take(160).collect();
                println!("           evidence: {short}");
            }
        }
        for note in &r.notes {
            let short: String = note.chars().take(200).collect();
            println!("         note: {short}");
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
        "label_cause_high",
        "matched_taxonomy",
        "is_pass",
    ])?;
    for r in &report.results {
        let signals = r
            .findings
            .iter()
            .map(|f| f.signal.as_str())
            .collect::<Vec<_>>()
            .join(";");
        let matched = r.matched_taxonomy.join(";");
        wtr.write_record([
            r.tool.as_str(),
            r.case_id.as_str(),
            if r.detected { "1" } else { "0" },
            signals.as_str(),
            r.label_cause_high.as_str(),
            matched.as_str(),
            if r.is_pass { "1" } else { "0" },
        ])?;
    }
    wtr.flush()?;
    let _ = File::options().append(true).open(path)?.flush();
    Ok(())
}
