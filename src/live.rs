use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::models::Case;

pub fn try_live_reproduce(case: &Case, timeout_sec: u64) -> (bool, String) {
    let Some(script) = case.files.get("reproduce.sh") else {
        return (false, "no reproduce.sh".into());
    };
    let script_path = Path::new(script);
    let Some(dir) = script_path.parent() else {
        return (false, "invalid reproduce.sh path".into());
    };

    let bash = find_bash();
    let Some(bash) = bash else {
        return (
            false,
            "bash not found (install Git Bash or WSL to use --live)".into(),
        );
    };

    let file_name = script_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("reproduce.sh");

    // std Command has no portable timeout on all platforms without extra crates;
    // we still invoke and rely on OS. Documented limitation for the skeleton.
    let _ = timeout_sec;
    let _ = Duration::from_secs(timeout_sec);

    match Command::new(&bash)
        .arg(file_name)
        .current_dir(dir)
        .output()
    {
        Ok(out) => {
            let mut tail = String::new();
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let s = stdout.chars().rev().take(400).collect::<String>();
            let e = stderr.chars().rev().take(400).collect::<String>();
            tail.push_str(&s.chars().rev().collect::<String>());
            tail.push_str(&e.chars().rev().collect::<String>());
            (
                true,
                format!("live exit={}; tail=\n{tail}", out.status.code().unwrap_or(-1)),
            )
        }
        Err(err) => (false, format!("live reproduce failed to start: {err}")),
    }
}

fn find_bash() -> Option<String> {
    if which("bash") {
        return Some("bash".into());
    }
    let candidate = Path::new(r"C:\Program Files\Git\bin\bash.exe");
    if candidate.is_file() {
        return Some(candidate.display().to_string());
    }
    None
}

fn which(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
