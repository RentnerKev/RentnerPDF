//! CLI for Spike D. `krilla-spike documents <dir>` writes the validation
//! documents; `krilla-spike pages <n> <file>` writes an n-page document and
//! prints the generation time (memory is measured by the caller).

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

fn write(path: PathBuf, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("{} ({} bytes)", path.display(), bytes.len());
    Ok(())
}

fn run(args: &[String]) -> Result<(), String> {
    match args {
        [command, directory] if command == "documents" => {
            let directory = PathBuf::from(directory);
            std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            write(
                directory.join("facturx-invoice.pdf"),
                &krilla_spike::facturx_invoice()?,
            )?;
            write(
                directory.join("accessible-report.pdf"),
                &krilla_spike::accessible_report()?,
            )?;
            Ok(())
        }
        [command, pages, file] if command == "pages" => {
            let pages: usize = pages.parse().map_err(|_| "pages must be a number")?;
            let start = Instant::now();
            let bytes = krilla_spike::text_document(pages)?;
            let elapsed = start.elapsed();
            write(PathBuf::from(file), &bytes)?;
            println!(
                "pages={pages} millis={} bytes={}",
                elapsed.as_millis(),
                bytes.len()
            );
            Ok(())
        }
        _ => Err("usage: krilla-spike documents <dir> | pages <n> <file>".to_owned()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
