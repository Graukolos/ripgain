use std::{ffi::OsStr, path::PathBuf};

use clap::Parser;
use itertools::Itertools;
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use ripgain::{Config, tag_album};

#[derive(Parser)]
struct Cli {
    albums: Vec<PathBuf>,
    #[arg(long, default_value_t=-23.)]
    target_level: f64,
    #[arg(long, default_value_t = true)]
    true_peak: bool,
    #[arg(long, default_value_t = true)]
    clipping_protection: bool,
    #[arg(long, default_value_t=-2.)]
    clipping_ceiling: f64,
    #[arg(long, default_value_t = true)]
    write_range: bool,
    #[arg(long, default_value_t = true)]
    write_reference_loudness: bool,
}

fn main() {
    let args = Cli::parse();
    let config = Config {
        target_level: args.target_level,
        true_peak: args.true_peak,
        clipping_protection: if args.clipping_protection {
            Some(args.clipping_ceiling)
        } else {
            None
        },
        write_range: args.write_range,
        write_reference_loudness: args.write_reference_loudness,
    };

    args.albums.par_iter().for_each(|album| {
        let song_files = album
            .read_dir()
            .expect("Path was not a directory")
            .map(|path| path.unwrap().path())
            .filter(|path| path.is_file() && path.extension() == Some(OsStr::new("flac")))
            .collect_vec();
        tag_album(&song_files, &config).unwrap();
    });
}
