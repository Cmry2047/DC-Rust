#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cli;
mod config;
mod hotkey;
mod platform;
mod scripts;
mod url_filter;

use std::io::{self, Write};
use std::process::ExitCode;

use cli::{Command, HELP_TEXT, VERSION, parse_args};
use config::{AppConfig, validate_config_file};
use hotkey::parse_hotkey;
use url_filter::classify_url;

fn write_out(s: &str) {
    let _ = io::stdout().write_all(s.as_bytes());
    let _ = io::stdout().flush();
}

fn write_err(s: &str) {
    let _ = io::stderr().write_all(s.as_bytes());
    let _ = io::stderr().flush();
}

fn main() -> ExitCode {
    let cmd = match parse_args(std::env::args().skip(1)) {
        Ok(c) => c,
        Err(msg) => {
            write_err(&format!("error: {msg}\n"));
            return ExitCode::from(2);
        }
    };

    match cmd {
        Command::PrintVersion => {
            write_out(&format!("dc-rust {VERSION}\n"));
            ExitCode::SUCCESS
        }
        Command::PrintHelp => {
            write_out(&format!("{HELP_TEXT}\n"));
            ExitCode::SUCCESS
        }
        Command::PrintDefaultConfig => match AppConfig::default().to_toml_string() {
            Ok(toml_str) => {
                write_out(&toml_str);
                ExitCode::SUCCESS
            }
            Err(msg) => {
                write_err(&format!("error: {msg}\n"));
                ExitCode::from(2)
            }
        },
        Command::ValidateConfig(path) => match validate_config_file(&path) {
            Ok(_) => {
                write_out("ok\n");
                ExitCode::SUCCESS
            }
            Err(msg) => {
                write_err(&format!("error: {msg}\n"));
                ExitCode::from(2)
            }
        },
        Command::CheckUrl(url) => match classify_url(&url) {
            Ok(action) => {
                write_out(&format!("{}\n", action.as_str()));
                ExitCode::SUCCESS
            }
            Err(msg) => {
                write_err(&format!("error: {msg}\n"));
                ExitCode::from(2)
            }
        },
        Command::CheckHotkey(spec) => match parse_hotkey(&spec) {
            Ok(parsed) => {
                write_out(&format!("valid: {}\n", parsed.canonical()));
                ExitCode::SUCCESS
            }
            Err(msg) => {
                write_err(&format!("error: {msg}\n"));
                ExitCode::from(2)
            }
        },
        Command::RunGui { start_minimized } => match app::run(start_minimized) {
            Ok(()) => ExitCode::SUCCESS,
            Err(msg) => {
                write_err(&format!("error: {msg}\n"));
                ExitCode::from(1)
            }
        },
    }
}
