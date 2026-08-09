#![warn(clippy::pedantic)]
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result};
use clap::{ArgAction, Parser};
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use ripgain::{Config, tag_album};

#[derive(Parser)]
#[allow(clippy::struct_excessive_bools)]
struct Cli {
    albums: Vec<PathBuf>,
    #[arg(long, default_value_t=-23.)]
    target_level: f64,
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, require_equals = true, default_value_t = true, default_missing_value = "true")]
    true_peak: bool,
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, require_equals = true, default_value_t = true, default_missing_value = "true")]
    clipping_protection: bool,
    #[arg(long, default_value_t=-2.)]
    clipping_ceiling: f64,
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, require_equals = true, default_value_t = true, default_missing_value = "true")]
    write_range: bool,
    #[arg(long, action = ArgAction::Set, num_args = 0..=1, require_equals = true, default_value_t = true, default_missing_value = "true")]
    write_reference_loudness: bool,
}

fn main() -> ExitCode {
    let args = Cli::parse();
    let mut config = Config::default();
    config.target_level = args.target_level;
    config.true_peak = args.true_peak;
    config.clipping_protection = if args.clipping_protection {
        Some(args.clipping_ceiling)
    } else {
        None
    };
    config.write_range = args.write_range;
    config.write_reference_loudness = args.write_reference_loudness;

    let failures: Vec<(&PathBuf, anyhow::Error)> = args
        .albums
        .par_iter()
        .filter_map(|album| {
            tag_album_at(album, &config)
                .err()
                .map(|error| (album, error))
        })
        .collect();

    for (album, error) in &failures {
        eprintln!("error: {}: {error:#}", album.display());
    }

    if failures.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("{} of {} albums failed", failures.len(), args.albums.len());
        ExitCode::FAILURE
    }
}

fn tag_album_at(album: &Path, config: &Config) -> Result<()> {
    let entries = album
        .read_dir()
        .with_context(|| format!("could not read directory {}", album.display()))?;

    let mut song_files = Vec::new();
    for entry in entries {
        let path = entry
            .with_context(|| format!("could not read entry in {}", album.display()))?
            .path();
        if path.is_file() && path.extension() == Some(OsStr::new("flac")) {
            song_files.push(path);
        }
    }

    if song_files.is_empty() {
        eprintln!("warning: no flac files in {}", album.display());
        return Ok(());
    }

    tag_album(&song_files, config)
        .with_context(|| format!("could not tag album {}", album.display()))
}
