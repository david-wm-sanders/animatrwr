//! Analyse same-stick interiors and optionally export an optimised copy.
mod export;
mod hollow;

use clap::{Parser, ValueEnum};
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
    about = "Analyse interior voxels or write a separate optimised RWR model."
)]
struct Cli {
    /// Original RWR model XML.
    model: PathBuf,
    /// Compare both methods without writing any files.
    #[arg(long, required_unless_present = "output", conflicts_with = "output")]
    analyse: bool,
    /// New XML file. Existing paths are never overwritten.
    #[arg(long)]
    output: Option<PathBuf>,
    /// Export filter (default neighbours). Faces can expose gaps.
    #[arg(long, value_enum, requires = "output", conflicts_with = "analyse")]
    method: Option<Method>,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Method {
    Neighbours,
    Faces,
}

impl Method {
    fn selection(self, analysis: &hollow::Analysis) -> (&'static str, &[bool]) {
        match self {
            Self::Neighbours => ("neighbours", &analysis.neighbours),
            Self::Faces => ("faces", &analysis.faces),
        }
    }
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
    let source = fs::read_to_string(&cli.model)?;
    let model = Model::from_xml(&source)?;
    let analysis = hollow::analyse(&model);
    let selected = cli.method.unwrap_or(Method::Neighbours);
    if let Some(path) = &cli.output {
        let (_, keep) = selected.selection(&analysis);
        if selected == Method::Faces {
            eprintln!("Warning: Faces can expose gaps or lose detail.");
        }
        export::save(&source, &model, keep, path)
            .map_err(|error| format!("cannot export {}: {error}", path.display()))?;
    }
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
    let action = if cli.analyse {
        "would remove"
    } else {
        "removed"
    };
    for method in [Method::Neighbours, Method::Faces] {
        if !cli.analyse && method != selected {
            continue;
        }
        let (method, keep) = method.selection(&analysis);
        let removed = keep.iter().filter(|&&kept| !kept).count();
        let total = keep.len();
        #[expect(
            clippy::cast_precision_loss,
            reason = "Only the displayed percentage is rounded"
        )]
        let reduction = 100.0 * removed as f64 / total.max(1) as f64;
        writeln!(
            out,
            "{method}: {action} {removed} ({reduction:.2}% of input), {} remaining",
            total - removed
        )?;
    }
    if let Some(output) = &cli.output {
        writeln!(out, "Saved {}", output.display())?;
    } else {
        writeln!(
            out,
            "Faces can expose gaps or lose detail. No files written."
        )?;
    }
    Ok(())
}
