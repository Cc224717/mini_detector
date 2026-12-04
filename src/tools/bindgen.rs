//! Bindgen adapter: run IT1 `reproduce.sh` when bash + bindgen CLI exist.

use std::fs;
use std::path::Path;
use std::process::Command;

use super::{LiveOutcome, ToolAdapter};
use crate::models::Case;

pub struct BindgenAdapter;

impl ToolAdapter for BindgenAdapter {
    fn name(&self) -> &'static str {
        "bindgen"
    }

    fn live_reproduce(&self, case: &Case, _timeout_sec: u64) -> LiveOutcome {
        let Some(script) = case.files.get("reproduce.sh") else {
            return LiveOutcome {
                ran: false,
                note: "no reproduce.sh".into(),
                live_log_path: None,
            };
        };
        let script_path = Path::new(script);
        let Some(dir) = script_path.parent() else {
            return LiveOutcome {
                ran: false,
                note: "invalid reproduce.sh path".into(),
                live_log_path: None,
            };
        };

        let Some(bash) = find_bash() else {
            return LiveOutcome {
                ran: false,
                note: "bash not found (Git Bash / WSL needed for --live)".into(),
                live_log_path: None,
            };
        };

        if !command_exists("bindgen") {
            return LiveOutcome {
                ran: false,
                note: "bindgen CLI not on PATH; offline logs will be used".into(),
                live_log_path: None,
            };
        }

        let file_name = script_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("reproduce.sh");

        match Command::new(&bash)
            .arg(file_name)
            .current_dir(dir)
            .output()
        {
            Ok(out) => {
                let mut log = String::new();
                log.push_str(&String::from_utf8_lossy(&out.stdout));
                if !log.is_empty() && !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str(&String::from_utf8_lossy(&out.stderr));

                let live_path = dir.join("error_message.live.txt");
                let write_note = match fs::write(&live_path, &log) {
                    Ok(()) => format!("wrote {}", live_path.display()),
                    Err(e) => format!("failed to write live log: {e}"),
                };

                LiveOutcome {
                    ran: true,
                    note: format!(
                        "live exit={} {}; tail={}",
                        out.status.code().unwrap_or(-1),
                        write_note,
                        tail(&log, 300)
                    ),
                    live_log_path: Some(live_path.display().to_string()),
                }
            }
            Err(err) => LiveOutcome {
                ran: false,
                note: format!("live reproduce failed to start: {err}"),
                live_log_path: None,
            },
        }
    }
}

fn tail(s: &str, n: usize) -> String {
    s.chars().rev().take(n).collect::<String>().chars().rev().collect()
}

fn find_bash() -> Option<String> {
    if command_exists("bash") {
        return Some("bash".into());
    }
    let candidate = Path::new(r"C:\Program Files\Git\bin\bash.exe");
    if candidate.is_file() {
        return Some(candidate.display().to_string());
    }
    None
}

fn command_exists(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
