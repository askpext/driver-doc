use super::*;
use std::io::{self, Write};
pub fn parse(args: &[String]) -> Result<Command, String> {
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    if args.last() == Some(&"--json") {
        args.pop();
    }
    match args.as_slice() {
        ["status"] => Ok(Command::Status),
        ["ui", "inspect"] => Ok(Command::Inspect),
        ["ui", "activate", id] if id.len() <= 256 => Ok(Command::Activate { id: (*id).into() }),
        ["navigate", section] => Ok(Command::Navigate {
            section: (*section).into(),
        }),
        ["processes", "list", rest @ ..] => {
            let mut sort = "memory".to_string();
            let mut limit = 20;
            for pair in rest.chunks(2) {
                match pair {
                    ["--sort", value] if ["memory", "cpu", "name"].contains(value) => {
                        sort = (*value).into()
                    }
                    ["--limit", value] => limit = value.parse().map_err(|_| "Invalid limit")?,
                    _ => {
                        return Err(
                            "Use processes list [--sort memory|cpu|name] [--limit 1..100]".into(),
                        );
                    }
                }
            }
            if !(1..=100).contains(&limit) {
                return Err("limit must be between 1 and 100".into());
            }
            Ok(Command::Processes { sort, limit })
        }
        ["notes", "search", query, rest @ ..] if query.len() <= 256 => {
            let limit = match rest {
                [] => 20,
                ["--limit", value] => value.parse().map_err(|_| "Invalid limit")?,
                _ => return Err("Use notes search QUERY [--limit 1..20]".into()),
            };
            if !(1..=20).contains(&limit) {
                return Err("limit must be between 1 and 20".into());
            }
            Ok(Command::NotesSearch {
                query: (*query).into(),
                limit,
            })
        }
        _ => Err("Unknown command. Run Nook.exe help for usage.".into()),
    }
}
pub fn run(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    if first == "mcp" {
        if args.len() != 1 {
            eprintln!("Use Nook.exe mcp. Enable Agent access in the GUI first.");
            return Some(2);
        }
        let result = mcp::serve(io::stdin().lock(), io::stdout().lock(), bridge::call);
        return Some(if let Err(error) = result {
            eprintln!("Nook MCP: {error}");
            1
        } else {
            0
        });
    }
    if ["help", "--help", "-h"].contains(&first) {
        println!(
            "Nook — local automation\n\nOpen Nook, click Agent access, and enable access for this Windows account.\nNotes search needs its separate permission. No server runs while access is off.\n\nNook.exe status --json\nNook.exe ui inspect --json\nNook.exe ui activate nav-files\nNook.exe navigate processes\nNook.exe processes list --sort memory --limit 20\nNook.exe notes search QUERY --limit 10\nNook.exe mcp\n\nIn PowerShell, pipe CLI output to ConvertFrom-Json to wait for the GUI executable.\nMCP uses stdin/stdout; never put credentials in its arguments.\nNo delete, uninstall, task termination, file writes, or system-setting writes are exposed."
        );
        return Some(0);
    }
    if !["status", "ui", "navigate", "processes", "notes"].contains(&first) {
        return None;
    }
    let result = parse(args).and_then(bridge::call);
    let (code, value) = match result {
        Ok(value) => (0, json!({"ok":true,"result":value})),
        Err(error) => (1, json!({"ok":false,"error":error})),
    };
    let output = serde_json::to_vec(&value).unwrap_or_default();
    let mut stdout = io::stdout().lock();
    let _ = stdout.write_all(&output);
    let _ = stdout.write_all(b"\n");
    Some(code)
}
