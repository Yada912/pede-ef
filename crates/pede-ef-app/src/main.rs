use clap::Parser;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "pede-ef",
    version,
    about = "pede-ef - pdf editor: high-performance Rust PDF editor, manipulator, and MCP server"
)]
struct Cli {
    /// Optional PDF file or .pedeef project folder to open on launch
    file: Option<PathBuf>,

    /// Path to a custom JSON theme file
    #[arg(long)]
    theme: Option<PathBuf>,

    /// Launch the window in OS fullscreen mode
    #[arg(short = 'f', long)]
    fullscreen: bool,

    /// Launch directly into fullscreen Presentation (Slideshow) mode
    #[arg(short = 'p', long)]
    present: bool,

    /// Starting slide/page number (1-based) when launching in Presentation mode
    #[arg(long, value_name = "PAGE")]
    slide: Option<usize>,

    /// Run headless as an MCP (Model Context Protocol) server over stdio
    #[arg(long)]
    mcp: bool,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    if cli.mcp {
        // Keep stdout clean for JSON-RPC frames; log diagnostics only to stderr.
        eprintln!("pede-ef MCP server starting on stdio...");
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        return rt.block_on(pede_ef_mcp::run_stdio());
    }

    pede_ef_ui::run_gui_with_options(pede_ef_ui::LaunchOptions {
        initial_file: cli.file,
        initial_theme: cli.theme,
        fullscreen: cli.fullscreen,
        present: cli.present,
        start_slide: cli.slide,
    })
}
