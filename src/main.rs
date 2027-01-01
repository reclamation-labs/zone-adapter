// SPDX-License-Identifier: MIT

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use zone_adapter::settings::Settings;

const HELP: &str = "\
Brings Match Engine to a SubSpace zone as a bot.

  zone-adapter --config FILE           start it
  zone-adapter --config FILE --check   read the settings and the secrets, and stop
  zone-adapter --version
  zone-adapter --help
";

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("zone-adapter: {why}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<(), String> {
    let mut config = None;
    let mut is_check = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--config" => config = Some(arguments.next().ok_or("--config needs a file")?),
            "--check" => is_check = true,
            "--version" => {
                println!("zone-adapter {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" => {
                print!("{HELP}");
                return Ok(());
            }
            other => return Err(format!("{other} is not an option; see --help")),
        }
    }
    let config = config.ok_or("--config is missing; see --help")?;
    let path = Path::new(&config);
    let text = std::fs::read_to_string(path).map_err(|e| format!("{config}: {e}"))?;
    let folder = path.parent().unwrap_or(Path::new(""));
    let settings = Settings::parse(&text, folder).map_err(|e| format!("{config}: {e}"))?;
    let password = settings
        .password
        .read()
        .map_err(|e| format!("zone.password: {e}"))?;
    zone_adapter::run::check_password(&password)?;
    let token = settings
        .token
        .read()
        .map_err(|e| format!("match_engine.token: {e}"))?;
    if is_check {
        println!("the settings and the secrets are fine");
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let signal = stop.clone();
    ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed)).map_err(|e| e.to_string())?;
    zone_adapter::run::run(settings, &password, &token, &stop)
}
