//! Child processes without console windows, with their output sent to the reporter.

use crate::progress::Reporter;
use anyhow::Result;
use std::io::{BufRead, BufReader};
use std::process::{Command, ExitStatus, Stdio};

/// Windows: no console window pops up for the child (the desktop app has none of its own).
pub fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Run `cmd` to the end, passing each line it prints (stdout and stderr) to `rep`.
pub fn run_logged(mut cmd: Command, rep: &Reporter) -> Result<ExitStatus> {
    hide_window(&mut cmd);
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null()).spawn()?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let r2 = rep.clone();
    let t = std::thread::spawn(move || {
        for line in BufReader::new(err).lines().map_while(Result::ok) {
            if !line.trim().is_empty() {
                r2.info(line);
            }
        }
    });
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        if !line.trim().is_empty() {
            rep.info(line);
        }
    }
    t.join().ok();
    Ok(child.wait()?)
}

/// Run `cmd` and return what it printed (stdout then stderr) and whether it succeeded.
pub fn output(mut cmd: Command) -> Result<(bool, String)> {
    hide_window(&mut cmd);
    let o = cmd.stdin(Stdio::null()).output()?;
    let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&o.stderr));
    Ok((o.status.success(), text))
}
