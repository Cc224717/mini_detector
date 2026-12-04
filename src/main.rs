mod checkers;
mod config;
mod discover;
mod eval;
mod labels;
mod live;
mod models;
mod pipeline;

use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use csv::Writer;

use crate::checkers::list_checker_names;
use crate::config::load_config;
use crate::models::Report;
use crate::pipeline::{run_pipeline, PipelineOpts};

#[derive(Debug, Parser)]
#[command(name = "mini_detector", about = "IT1 interop-tool bug detection skeleton (Rust)")]
struct Cli {
    /// Override path to IT1/testcases
    #[arg(long)]
    testcase_root: Option<PathBuf>,

    /// Override path to IT1/labelling_bugs
    #[arg(long)]
    label_root: Option<PathBuf>,

    /// Filter by tool (repeatable)
    #[arg(long, value_parser = ["bindgen", "cbindgen", "cxx"])]
    tool: Vec<String>,

    /// Comma-separated case ids, e.g. 5,8,12
    #[arg(long, default_value = "")]
    ids: String,

    /// Only scan first N cases
    #[arg(long)]
    limit: Option<usize>,

    /// Also try running reproduce.sh
    #[arg(long)]
    live: bool,

    /// Optional JSON config path
    #[arg(long)]
    config: Option<PathBuf>,

    /// Only run these checkers (comma-separated)
    #[arg(long, default_value = "")]
    checkers: String,

    /// JSON report path
    #[arg(long, default_value = "out/report.json")]
    out: PathBuf,

    /// List registered checker names and exit
    #[arg(long)]
    list_checkers: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    if cli.list_checkers {
        for name in list_checker_names() {
            println!("{name}");
        }
        return Ok(());
    }

    let mut cfg = load_config(cli.config.as_deref());
    if let Some(p) = cli.testcase_root {
        cfg.testcase_root = Some(p);
    }
    if let Some(p) = cli.label_root {
        cfg.label_root = Some(p);
    }
    if cli.live {
        cfg.live = true;
    }

    let ids: Vec<String> = cli
        .ids
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let checker_names: Vec<String> = cli
        .checkers
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let tools = if cli.tool.is_empty() {
        None
    } else {
        Some(cli.tool.as_slice())
    };
    let ids_ref = if ids.is_empty() {
        None
    } else {
        Some(ids.as_slice())
    };
    let checkers_ref = if checker_names.is_empty() {
        None
    } else {
        Some(checker_names.as_slice())
    };

    let report = run_pipeline(PipelineOpts {
        cfg,
        tools,
        ids: ids_ref,
        limit: cli.limit,
        checker_names: checkers_ref,
    })?;

    print_summary(&report);
    write_json(&report, &cli.out)?;
    let csv_path = cli.out.with_extension("csv");
    write_csv(&report, &csv_path)?;
    println!("{}", "-".repeat(72));
    println!("wrote {}", cli.out.display());
    println!("wrote {}", csv_path.display());
    Ok(())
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
        println!("eval: {eval}");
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
    // Keep file handle happy on Windows
    let _ = File::options().append(true).open(path)?.flush();
    Ok(())
}
