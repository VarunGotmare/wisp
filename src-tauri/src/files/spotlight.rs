//! macOS: Spotlight through `mdfind`, with a deadline. Everything has no Mac
//! version; Spotlight is the index macOS already keeps. (Apps with their own
//! index, such as Cardinal, exist if Spotlight ever proves too limited.)
//!
//! Built and tested on every platform; only used on macOS, where Kit as a
//! whole has not been run.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use super::backend::{Engine, Found, CANDIDATES};
use std::io::BufRead;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Instant;

const MDFIND: &str = "/usr/bin/mdfind";

pub struct Spotlight;

/// A metadata query for entries with any of the words in their name. Spotlight
/// cannot match paths, so Kit's ranking checks the other words.
fn metadata_query(words: &[String], loose: bool) -> Option<String> {
    let clauses: Vec<String> = words
        .iter()
        .map(|w| w.replace('*', ""))
        .filter(|w| !w.is_empty())
        .map(|w| {
            let literal = |c: char| match c {
                '"' | '\\' => format!("\\{c}"),
                _ => c.to_string(),
            };
            let separator = if loose { "*" } else { "" };
            let pattern: Vec<String> = w.chars().map(literal).collect();
            format!("kMDItemFSName == \"*{}*\"cd", pattern.join(separator))
        })
        .collect();
    (!clauses.is_empty()).then(|| clauses.join(" || "))
}

/// Runs `command` and returns up to `limit` lines, killing it at the deadline.
fn lines(mut command: Command, limit: usize, deadline: Instant) -> Result<Vec<String>, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let output = child.stdout.take().ok_or("no output")?;
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(output)
            .lines()
            .map_while(Result::ok)
        {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut out = Vec::new();
    let mut timed_out = false;
    while out.len() < limit {
        let left = deadline.saturating_duration_since(Instant::now());
        match receive.recv_timeout(left) {
            Ok(line) => out.push(line),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                timed_out = true;
                break;
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    // A slow query that found something is still worth showing.
    if timed_out && out.is_empty() {
        return Err("Spotlight did not answer in time".into());
    }
    Ok(out)
}

impl Engine for Spotlight {
    fn name(&self) -> &'static str {
        "Spotlight"
    }

    fn available(&self) -> bool {
        std::path::Path::new(MDFIND).is_file()
    }

    fn query(
        &self,
        words: &[String],
        loose: bool,
        deadline: Instant,
    ) -> Result<Vec<Found>, String> {
        let Some(query) = metadata_query(words, loose) else {
            return Ok(Vec::new());
        };
        let mut command = Command::new(MDFIND);
        command.arg(query);
        Ok(lines(command, CANDIDATES, deadline)?
            .into_iter()
            .filter_map(|path| {
                let meta = std::fs::symlink_metadata(&path).ok()?;
                Some(Found {
                    is_dir: meta.is_dir(),
                    size: meta.is_file().then_some(meta.len()),
                    modified: meta.modified().ok(),
                    path,
                })
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_an_escaped_metadata_query() {
        let words = ["kit".to_string(), "a\"b*".to_string()];
        assert_eq!(
            metadata_query(&words, false).unwrap(),
            r#"kMDItemFSName == "*kit*"cd || kMDItemFSName == "*a\"b*"cd"#
        );
        assert_eq!(
            metadata_query(&words[..1], true).unwrap(),
            r#"kMDItemFSName == "*k*i*t*"cd"#
        );
        assert_eq!(metadata_query(&["*".to_string()], false), None);
    }
}
