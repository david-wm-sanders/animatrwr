//! Read-only analysis of same-stick interiors in RWR model XML.
mod hollow;

use clap::Parser;
use rwr_data::Model;
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

#[derive(Parser)]
#[command(
    version,
    about = "Identify interior voxels in an RWR model without changing the file."
)]
struct Cli {
    /// Original RWR model XML.
    model: PathBuf,
    /// Compare both methods without writing any files.
    #[arg(long, required = true)]
    analyse: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hollowrwr: {}: {error}", cli.model.display());
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> Result<(), Box<dyn std::error::Error>> {
    let model = Model::from_xml(&fs::read_to_string(&cli.model)?)?;
    let analysis = hollow::analyse(&model);
    let mut out = io::stdout().lock();
    writeln!(out, "Model: {}", cli.model.display())?;
    writeln!(
        out,
        "Input: {} voxels, {} eligible",
        model.voxels.len(),
        analysis.eligible
    )?;
    writeln!(
        out,
        "Skipped voxels: {} unbound, {} with conflicting bindings, {} non-opaque",
        model.diagnostics.unbound_voxels, analysis.conflicting, analysis.non_opaque
    )?;
    for (method, keep) in [
        ("neighbours", analysis.neighbours),
        ("faces", analysis.faces),
    ] {
        let removed = keep.iter().filter(|&&kept| !kept).count();
        let total = keep.len();
        #[expect(
            clippy::cast_precision_loss,
            reason = "Only the displayed percentage is rounded"
        )]
        let reduction = 100.0 * removed as f64 / total.max(1) as f64;
        writeln!(
            out,
            "{method}: would remove {removed} ({reduction:.2}% of input), {} remaining",
            total - removed
        )?;
    }
    writeln!(
        out,
        "Faces can expose gaps or lose detail. No files written."
    )?;
    Ok(())
}
