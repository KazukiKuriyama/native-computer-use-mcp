mod core;
mod mcp;
mod platform;

use std::env;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use crate::core::ServerConfig;
use crate::mcp::Server;

fn parse_args() -> Result<Option<ServerConfig>, String> {
    let mut recordings_dir: Option<PathBuf> = None;
    let mut indicator_enabled = env::var_os("DESKTOP_CONTROL_NO_INDICATOR")
        .map(|v| v.is_empty() || v == "0")
        .unwrap_or(true);
    let mut background_only = env::var_os("DESKTOP_CONTROL_BACKGROUND_ONLY")
        .map(|v| !v.is_empty() && v != "0")
        .unwrap_or(false);

    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let s = arg.to_string_lossy();
        match s.as_ref() {
            "-h" | "--help" => {
                println!(
                    "native-computer-use-mcp {}\n\
                     \n\
                     Usage: native-computer-use-mcp [OPTIONS]\n\
                     \n\
                     Options:\n\
                       --recordings-dir <DIR>  Enable opt-in screen recording tools using this existing directory\n\
                       --no-indicator          Disable the on-screen control indicator\n\
                       --background-only       Hide tools that move the real pointer, type on the real\n\
                                               keyboard or steal focus, so a human can keep working\n\
                       -V, --version           Print version\n\
                       -h, --help              Print help",
                    env!("CARGO_PKG_VERSION")
                );
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("native-computer-use-mcp {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--no-indicator" => {
                indicator_enabled = false;
            }
            "--background-only" => {
                background_only = true;
            }
            "--recordings-dir" => {
                let path = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or_else(|| "--recordings-dir requires a directory path".to_string())?;
                if !path.is_dir() {
                    return Err(format!(
                        "--recordings-dir must point to an existing directory: {}",
                        path.display()
                    ));
                }
                recordings_dir = Some(path.canonicalize().unwrap_or(path));
            }
            other => {
                return Err(format!("Unknown argument: {other}"));
            }
        }
    }

    Ok(Some(ServerConfig {
        recordings_dir,
        indicator_enabled,
        background_only,
    }))
}

fn main() -> ExitCode {
    let config = match parse_args() {
        Ok(Some(cfg)) => cfg,
        Ok(None) => return ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            return ExitCode::from(2);
        }
    };

    let mut server = Server::new(config);
    if let Err(err) = server.enable_extensions() {
        eprintln!("error: {err}");
        return ExitCode::FAILURE;
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(err) => {
                eprintln!("stdin read error: {err}");
                break;
            }
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = server.handle_line(trimmed) {
            if let Err(err) = serde_json::to_writer(&mut out, &response)
                .map_err(io::Error::from)
                .and_then(|_| out.write_all(b"\n"))
                .and_then(|_| out.flush())
            {
                eprintln!("stdout write error: {err}");
                break;
            }
        }
    }

    ExitCode::SUCCESS
}
