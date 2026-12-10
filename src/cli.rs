use clap::{Parser, Subcommand};

use crate::monitor::DisplayTarget;
use crate::window::Layout;

/// Move all windows to one display
#[derive(Parser)]
#[command(version, about, long_about = None)]
#[command(arg_required_else_help = false)]
pub struct Cli {
    /// Target display: a number from `herd list`, "primary", or "builtin" (laptop screen)
    #[arg(short, long, value_name = "N|primary|builtin")]
    pub display: Option<DisplayTarget>,

    /// How to arrange windows on the target display
    #[arg(short, long, value_enum, default_value_t = crate::window::Layout::Cascade)]
    pub layout: Layout,

    /// Show what would happen without moving windows
    #[arg(short = 'n', long)]
    pub dry_run: bool,

    /// Print a line for every window, including skipped ones
    #[arg(short, long)]
    pub verbose: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// List displays and their windows
    List,
    /// Restore windows to their previous positions
    Undo,
    /// Show version with animated logo
    Version,
}
