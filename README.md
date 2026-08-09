# Description

A parallel replaygain scanner library (with a companion executable).
Compared to rsgain, we only support flac (for now), but are significantly faster for scans of fewer albums than processor cores and slightly faster for large libraries.
Additionally we support loudness range tags.

Any channel layout is supported (mono, stereo, and multichannel), for any bit depth flac allows.

# Usage

## Scanning

`scan_song` and `scan_album` analyse files without modifying them, which is useful
for dry runs and for reporting:

```rust
let config = ripgain::Config::default();

let scan = ripgain::scan_album(&song_files, &config)?;
for (path, track) in song_files.iter().zip(scan.tracks()) {
    println!("{:>7.2} dB  {:.6}  {}", track.gain(), track.peak(), path.display());
}
println!("album: {:.2} dB, peak {:.6}", scan.album().gain(), scan.album().peak());
```

`range()` returns `Option<f64>`, and is `None` when `write_range` is disabled.
`scan_album` returns an error if given an empty slice.

## Tagging

`tag_song` and `tag_album` scan and then write the tags in one step. Any
pre-existing ReplayGain tags are removed first, so re-tagging never leaves stale
values behind:

```rust
let config = ripgain::Config::default();

for album in albums {
    let song_files = album
        .read_dir()?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|path| path.is_file() && path.extension() == Some(OsStr::new("flac")))
        .collect::<Vec<_>>();
    ripgain::tag_album(&song_files, &config)?;
}
```

## Configuration

`Config` is `#[non_exhaustive]`, so build it from `Config::default()` and adjust
the fields you care about. New options can then be added without a breaking
change:

```rust
let mut config = ripgain::Config::default();
config.target_level = -18.;
config.write_range = false;
```

**Target level.** The default is -23 LUFS (EBU R128), not the -18 LUFS specified
by ReplayGain 2.0. Files tagged with the default will therefore play about 5 dB
quieter than RG2 expects in players that honour the tags. Set
`target_level` to `-18.` if you want RG2-conformant output.
`REPLAYGAIN_REFERENCE_LOUDNESS` always reflects the target level actually used.

# Command line

```
ripgain [OPTIONS] [ALBUMS]...
```

Each argument is a directory; every `.flac` file directly inside it is treated as
one album. Albums are processed in parallel, and a failure in one album does not
stop the others — errors are reported per album on stderr and the exit status is
non-zero if any album failed.

Boolean options default to enabled and are disabled with an attached `=false`:

```
ripgain --true-peak=false --write-range=false ./album
```

| Option | Default | Meaning |
| --- | --- | --- |
| `--target-level <N>` | `-23` | Target loudness in LUFS |
| `--true-peak[=BOOL]` | `true` | Use true peak instead of sample peak |
| `--clipping-protection[=BOOL]` | `true` | Reduce gain to avoid clipping |
| `--clipping-ceiling <N>` | `-2` | Peak ceiling in dB for clipping protection |
| `--write-range[=BOOL]` | `true` | Write `REPLAYGAIN_*_RANGE` tags |
| `--write-reference-loudness[=BOOL]` | `true` | Write `REPLAYGAIN_REFERENCE_LOUDNESS` |

# Installation

```
cargo install ripgain --features bin
```

# License

MIT, see [LICENSE](LICENSE).
