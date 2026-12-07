//! Shared helpers for live reproduce adapters (Windows / WSL / Git Bash).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::LiveOutcome;
use crate::models::Case;

pub fn live_from_reproduce_sh(case: &Case, timeout_sec: u64, tool_cli: &str) -> LiveOutcome {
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

    ensure_cargo_bin_on_path();
    if tool_cli != "cargo" && !command_exists(tool_cli) {
        return LiveOutcome {
            ran: false,
            note: format!("{tool_cli} CLI not on PATH; offline logs will be used"),
            live_log_path: None,
        };
    }

    // Prefer direct Windows CLI (no bash). Fall back to bash/WSL for complex scripts.
    let script_text = fs::read_to_string(script_path).unwrap_or_default();
    if let Some(mut cmd) = build_direct_command(dir, &script_text, tool_cli) {
        apply_tool_env(&mut cmd);
        return finish_live(dir, "direct", &mut cmd, timeout_sec);
    }

    let file_name = script_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("reproduce.sh");

    let runner = match find_shell_runner(dir, file_name) {
        Ok(r) => r,
        Err(note) => {
            return LiveOutcome {
                ran: false,
                note,
                live_log_path: None,
            };
        }
    };

    let mut cmd = Command::new(&runner.program);
    cmd.args(&runner.args).current_dir(&runner.cwd);
    apply_tool_env(&mut cmd);
    finish_live(dir, runner.kind, &mut cmd, timeout_sec)
}

fn finish_live(
    dir: &Path,
    kind: &str,
    cmd: &mut Command,
    timeout_sec: u64,
) -> LiveOutcome {
    match run_with_timeout(cmd, timeout_sec) {
        Ok(out) => {
            let mut log = String::new();
            log.push_str(&String::from_utf8_lossy(&out.stdout));
            if !log.is_empty() && !log.ends_with('\n') {
                log.push('\n');
            }
            log.push_str(&String::from_utf8_lossy(&out.stderr));
            // Successful codegen often prints nothing; record a breadcrumb + output head.
            if log.trim().is_empty() {
                log.push_str(&format!("(live {kind} exit={})\n", out.status_code));
                for name in [
                    "generated_bindings.rs",
                    "generated_binding.h",
                    "generated_binding.hpp",
                    "mod.rs",
                ] {
                    let p = dir.join(name);
                    if let Ok(text) = fs::read_to_string(&p) {
                        let head: String = text.chars().take(800).collect();
                        log.push_str(&format!("--- {name} head ---\n{head}\n"));
                        break;
                    }
                }
            }

            let live_path = dir.join("error_message.live.txt");
            let write_note = match fs::write(&live_path, &log) {
                Ok(()) => format!("wrote {}", live_path.display()),
                Err(e) => format!("failed to write live log: {e}"),
            };

            LiveOutcome {
                ran: true,
                note: format!(
                    "live via {kind} exit={} {}; tail={}",
                    out.status_code,
                    write_note,
                    tail(&log, 300)
                ),
                live_log_path: Some(live_path.display().to_string()),
            }
        }
        Err(err) => LiveOutcome {
            ran: false,
            note: format!("live reproduce failed: {err}"),
            live_log_path: None,
        },
    }
}

fn ensure_cargo_bin_on_path() {
    if let Some(cargo_bin) = cargo_bin_dir() {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut new_path = std::ffi::OsString::new();
        new_path.push(&cargo_bin);
        new_path.push(";");
        new_path.push(old);
        std::env::set_var("PATH", new_path);
    }
    if let Ok(llvm) = find_libclang_dir() {
        std::env::set_var("LIBCLANG_PATH", llvm);
    }
}

fn apply_tool_env(cmd: &mut Command) {
    if let Some(cargo_bin) = cargo_bin_dir() {
        let old = std::env::var_os("PATH").unwrap_or_default();
        let mut new_path = std::ffi::OsString::new();
        new_path.push(&cargo_bin);
        new_path.push(";");
        new_path.push(old);
        cmd.env("PATH", new_path);
    }
    if let Ok(llvm) = find_libclang_dir() {
        cmd.env("LIBCLANG_PATH", llvm);
    }
}

/// Parse a simple one-liner `bindgen|cbindgen|cxxbridge ...` from reproduce.sh.
fn build_direct_command(dir: &Path, script_text: &str, tool_cli: &str) -> Option<Command> {
    let tools = ["bindgen", "cbindgen", "cxxbridge"];
    for raw in script_text.lines() {
        let mut line = raw.trim().trim_start_matches('\u{feff}').to_string();
        if line.ends_with('\r') {
            line.pop();
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('$') {
            line = rest.trim().to_string();
        }
        // skip compound scripts for direct mode
        if line.contains("&&") || line.contains('|') {
            continue;
        }

        let tokens = split_argv(&line);
        if tokens.is_empty() {
            continue;
        }
        let prog = tokens[0].trim_end_matches(".exe");
        if !tools.contains(&prog) {
            continue;
        }
        if tool_cli != "cargo" && prog != tool_cli {
            continue;
        }

        let mut cmd = Command::new(prog);
        cmd.args(&tokens[1..]).current_dir(dir);
        return Some(cmd);
    }
    None
}

fn split_argv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            '\\' if !in_single => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

struct ShellRunner {
    kind: &'static str,
    program: String,
    args: Vec<String>,
    cwd: PathBuf,
}

fn find_shell_runner(dir: &Path, script: &str) -> Result<ShellRunner, String> {
    if let Some(bash) = find_native_bash() {
        return Ok(ShellRunner {
            kind: "bash",
            program: bash,
            args: vec![script.to_string()],
            cwd: dir.to_path_buf(),
        });
    }

    if wsl_available() {
        let wsl_dir =
            to_wsl_path(dir).ok_or_else(|| "cannot map case dir to WSL path".to_string())?;
        let cargo_bin = cargo_bin_dir()
            .and_then(|p| to_wsl_path(&p))
            .unwrap_or_default();
        let libclang = find_libclang_dir()
            .ok()
            .and_then(|p| to_wsl_path(Path::new(&p)))
            .unwrap_or_default();

        let mut exports = String::from("export PATH=\"/usr/bin:/bin:$PATH\"; ");
        if !libclang.is_empty() {
            exports.push_str(&format!("export LIBCLANG_PATH=\"{libclang}\"; "));
        }
        if !cargo_bin.is_empty() {
            exports.push_str(&format!("export PATH=\"/usr/bin:/bin:{cargo_bin}:$PATH\"; "));
        }
        let remote = format!(
            "{exports}cd \"{wsl_dir}\" && \
             /usr/bin/tr -d '\\r' < \"./{script}\" | \
             /usr/bin/sed -E -e 's/^[[:space:]]*\\$[[:space:]]+//' \
                    -e 's/(^|[[:space:]])bindgen([[:space:]])/\\1bindgen.exe\\2/g' \
                    -e 's/(^|[[:space:]])cbindgen([[:space:]])/\\1cbindgen.exe\\2/g' \
                    -e 's/(^|[[:space:]])cxxbridge([[:space:]])/\\1cxxbridge.exe\\2/g' \
               > /tmp/mini_detector_live_repro.sh && \
             bash /tmp/mini_detector_live_repro.sh"
        );
        return Ok(ShellRunner {
            kind: "wsl",
            program: "wsl".into(),
            args: vec!["-e".into(), "bash".into(), "-lc".into(), remote],
            cwd: dir.to_path_buf(),
        });
    }

    Err("bash not found (Git Bash / WSL needed for complex --live scripts)".into())
}

fn find_native_bash() -> Option<String> {
    if command_exists("bash") {
        return Some("bash".into());
    }
    let candidate = Path::new(r"C:\Program Files\Git\bin\bash.exe");
    if candidate.is_file() {
        return Some(candidate.display().to_string());
    }
    None
}

fn wsl_available() -> bool {
    Command::new("wsl")
        .args(["-e", "bash", "-lc", "echo ok"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn to_wsl_path(path: &Path) -> Option<String> {
    let s = path.to_str()?;
    if s.len() >= 3 && s.as_bytes()[1] == b':' {
        let drive = s.chars().next()?.to_ascii_lowercase();
        let rest = s[2..].replace('\\', "/");
        return Some(format!("/mnt/{drive}{rest}"));
    }
    None
}

fn cargo_bin_dir() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("CARGO_HOME") {
        let p = PathBuf::from(home).join("bin");
        if p.is_dir() {
            return Some(p);
        }
    }
    if let Ok(home) = std::env::var("USERPROFILE") {
        let p = PathBuf::from(home).join(".cargo").join("bin");
        if p.is_dir() {
            return Some(p);
        }
    }
    None
}

fn find_libclang_dir() -> Result<String, ()> {
    if let Ok(p) = std::env::var("LIBCLANG_PATH") {
        if Path::new(&p).is_dir() {
            return Ok(p);
        }
    }
    for cand in [
        r"C:\Program Files\LLVM\bin",
        r"C:\Program Files\LLVM\lib",
        r"C:\Program Files (x86)\LLVM\bin",
    ] {
        let p = Path::new(cand);
        if p.join("libclang.dll").is_file() || p.is_dir() {
            return Ok(cand.to_string());
        }
    }
    Err(())
}

fn command_exists(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn tail(s: &str, n: usize) -> String {
    s.chars().rev().take(n).collect::<String>().chars().rev().collect()
}

struct ProcOut {
    status_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn run_with_timeout(cmd: &mut Command, timeout_sec: u64) -> Result<ProcOut, String> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn: {e}"))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "missing stdout pipe".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "missing stderr pipe".to_string())?;

    let t_out = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        buf
    });
    let t_err = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        buf
    });

    let deadline = Instant::now() + Duration::from_secs(timeout_sec.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("timeout after {timeout_sec}s"));
                }
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("wait: {e}")),
        }
    };

    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();
    Ok(ProcOut {
        status_code: status.code().unwrap_or(-1),
        stdout,
        stderr,
    })
}
