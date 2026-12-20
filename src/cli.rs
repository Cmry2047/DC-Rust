use std::path::PathBuf;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const HELP_TEXT: &str = "\
DC Rust 1.0.0 - Ultra-lightweight native Rust Discord desktop client

Usage: dc-rust [OPTIONS]

Options:
  --minimized                 Start minimized to the system tray
  --autostart                 Start minimized on Windows login
  --print-default-config      Print default config.toml to stdout
  --validate-config <PATH>    Validate a config.toml file
  --check-url <URL>           Classify URL as allow, block, or external
  --check-hotkey <SPEC>       Validate and normalize a hotkey string
  -h, --help                  Print this help message
  -V, --version               Print version";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    RunGui { start_minimized: bool },
    PrintVersion,
    PrintHelp,
    PrintDefaultConfig,
    ValidateConfig(PathBuf),
    CheckUrl(String),
    CheckHotkey(String),
}

pub fn parse_args<I>(args: I) -> Result<Command, String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    let Some(first) = iter.next() else {
        return Ok(Command::RunGui {
            start_minimized: false,
        });
    };

    match first.as_str() {
        "-V" | "--version" => {
            if let Some(extra) = iter.next() {
                return Err(format!("unknown argument: {extra}"));
            }
            Ok(Command::PrintVersion)
        }
        "-h" | "--help" => {
            if let Some(extra) = iter.next() {
                return Err(format!("unknown argument: {extra}"));
            }
            Ok(Command::PrintHelp)
        }
        "--print-default-config" => {
            if let Some(extra) = iter.next() {
                return Err(format!("unknown argument: {extra}"));
            }
            Ok(Command::PrintDefaultConfig)
        }
        "--validate-config" => {
            let path = iter
                .next()
                .ok_or_else(|| "missing value for --validate-config".to_string())?;
            if let Some(extra) = iter.next() {
                return Err(format!("unknown argument: {extra}"));
            }
            Ok(Command::ValidateConfig(PathBuf::from(path)))
        }
        "--check-url" => {
            let url = iter
                .next()
                .ok_or_else(|| "missing value for --check-url".to_string())?;
            if let Some(extra) = iter.next() {
                return Err(format!("unknown argument: {extra}"));
            }
            Ok(Command::CheckUrl(url))
        }
        "--check-hotkey" => {
            let spec = iter
                .next()
                .ok_or_else(|| "missing value for --check-hotkey".to_string())?;
            if let Some(extra) = iter.next() {
                return Err(format!("unknown argument: {extra}"));
            }
            Ok(Command::CheckHotkey(spec))
        }
        "--minimized" | "--autostart" => {
            for extra in iter {
                if extra != "--minimized" && extra != "--autostart" {
                    return Err(format!("unknown argument: {extra}"));
                }
            }
            Ok(Command::RunGui {
                start_minimized: true,
            })
        }
        other => Err(format!("unknown argument: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gui_default() {
        assert_eq!(
            parse_args(Vec::<String>::new()).unwrap(),
            Command::RunGui {
                start_minimized: false
            }
        );
    }

    #[test]
    fn parses_minimized() {
        assert_eq!(
            parse_args(vec!["--autostart".to_string()]).unwrap(),
            Command::RunGui {
                start_minimized: true
            }
        );
    }

    #[test]
    fn rejects_unknown_flag() {
        assert_eq!(
            parse_args(vec!["--unknown-flag".to_string()]).unwrap_err(),
            "unknown argument: --unknown-flag"
        );
    }
}
