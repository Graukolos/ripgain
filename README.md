# Description

A parallel replaygain scanner library (with a companion executable).
Compared to rsgain, we only support flac (for now), but are significantly faster for scans of fewer albums than processor cores and slightly faster for large libaries.
Additionally we support loudness range tags.

# Usage 
```rust
let config = ripgain::Config::default();

for album in albums {
    let song_files = album
        .read_dir()
        .expect("Not a directory")
        .map(|path| path.unwrap().path())
        .filter(|path| path.is_file() && path.extension() == Some(OsStr::new("flac")))
        .collect_vec();
    ripgain::tag_album(&song_files, &config).unwrap();
}
```

# Installation
```
cargo install --git https://codeberg.org/graukolos/ripgain --features bin
```