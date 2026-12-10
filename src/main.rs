mod cli;
mod error;
mod herd;
mod monitor;
mod platform;
mod snapshot;
mod version;
mod window;

use anyhow::Result;
use clap::Parser;
use cli::{Cli, Commands};

fn main() -> Result<()> {
    env_logger::init();

    let cli = Cli::parse();

    if let Some(Commands::Version) = cli.command {
        version::print_version();
        return Ok(());
    }

    // DPI awareness on Windows, Accessibility permission on macOS. Must precede any window calls.
    platform::init()?;

    match cli.command {
        Some(Commands::List) => herd::list_displays()?,
        Some(Commands::Undo) => herd::undo()?,
        Some(Commands::Version) => unreachable!(),
        None => herd::run(herd::Options {
            display: cli.display,
            layout: cli.layout,
            dry_run: cli.dry_run,
            verbose: cli.verbose,
        })?,
    }

    Ok(())
}
