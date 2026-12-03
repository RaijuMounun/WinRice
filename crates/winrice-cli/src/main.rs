//! `winrice` developer CLI. Commands (validate, plan, apply, rollback, status,
//! history, doctor) arrive with the milestones that build them.

use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            println!("winrice {}", winrice_core::VERSION);
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: winrice --version");
            ExitCode::from(2)
        }
    }
}
