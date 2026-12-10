use std::env;
use std::fs;
use std::path::PathBuf;

use markdown_pdf::{render, Options, Paper};

fn usage() -> &'static str {
    "usage: cargo run --example md2pdf -- IN.md [OUT.pdf] [--paper a4|letter|legal|a5] [--toc] [--margin 20] [--size 11] [--font NAME] [--no-page-numbers]"
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let input = PathBuf::from(args.next().ok_or_else(|| usage().to_owned())?);
    let mut output = None;
    let mut opts = Options::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--paper" => {
                opts.paper = Paper::parse(&args.next().ok_or("--paper needs a value")?)
                    .ok_or("unknown paper")?
            }
            "--toc" => opts.toc = true,
            "--margin" => {
                opts.margin_mm = args
                    .next()
                    .ok_or("--margin needs a value")?
                    .parse()
                    .map_err(|_| "invalid margin")?
            }
            "--size" => {
                opts.font_size_pt = args
                    .next()
                    .ok_or("--size needs a value")?
                    .parse()
                    .map_err(|_| "invalid size")?
            }
            "--font" => opts.font_family = args.next().ok_or("--font needs a value")?,
            "--no-page-numbers" => opts.page_numbers = false,
            _ if arg.starts_with('-') => return Err(format!("unknown option: {arg}\n{}", usage())),
            _ if output.is_none() => output = Some(PathBuf::from(arg)),
            _ => return Err(usage().to_owned()),
        }
    }
    if !(5..=50).contains(&opts.margin_mm) || !(8..=16).contains(&opts.font_size_pt) {
        return Err("margin must be 5–50 mm and size must be 8–16 pt".into());
    }
    let markdown = fs::read_to_string(&input).map_err(|e| format!("{}: {e}", input.display()))?;
    let output = output.unwrap_or_else(|| input.with_extension("pdf"));
    let bytes = render(&markdown, input.parent(), &opts)?;
    fs::write(&output, bytes).map_err(|e| format!("{}: {e}", output.display()))?;
    eprintln!("Wrote {}", output.display());
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
