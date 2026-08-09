#![warn(clippy::pedantic)]
use std::{fmt, path::Path};

use anyhow::{Result, bail};
use claxon::FlacReader;
use ebur128::{EbuR128, Mode};
use metaflac::Tag;
use rayon::prelude::*;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Config {
    pub target_level: f64,
    pub true_peak: bool,
    pub clipping_protection: Option<f64>,
    pub write_range: bool,
    pub write_reference_loudness: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            target_level: -23.,
            true_peak: true,
            clipping_protection: Some(-2.),
            write_range: true,
            write_reference_loudness: true,
        }
    }
}

/// Analyses a single flac file without modifying it.
///
/// # Errors
///
/// Returns an error if the file cannot be opened or decoded, or if the loudness
/// analyser rejects the stream's channel count or sample rate.
pub fn scan_song(song_file: impl AsRef<Path>, config: &Config) -> Result<TrackData> {
    scan_file(song_file, config)
}

/// Analyses a set of flac files as one album without modifying them.
///
/// # Errors
///
/// Returns an error if `song_files` is empty, if any file fails to scan, or if
/// the per-track results cannot be combined into an album measurement.
pub fn scan_album(song_files: &[impl AsRef<Path> + Sync], config: &Config) -> Result<AlbumScan> {
    if song_files.is_empty() {
        bail!("cannot scan an album with no files");
    }

    let tracks: Vec<TrackData> = song_files
        .par_iter()
        .map(|file| scan_file(file, config))
        .collect::<Result<_>>()?;

    let album_peak = tracks
        .iter()
        .map(|track_data| track_data.peak)
        .fold(0.0f64, f64::max);
    let album_loudness =
        EbuR128::loudness_global_multiple(tracks.iter().map(|track_data| &track_data.ebur128))?;
    let mut album_gain = config.target_level - album_loudness;
    if let Some(ceiling) = config.clipping_protection {
        album_gain = clipping_protection(album_peak, album_gain, ceiling);
    }

    let album_range = if config.write_range {
        Some(EbuR128::loudness_range_multiple(
            tracks.iter().map(|track_data| &track_data.ebur128),
        )?)
    } else {
        None
    };

    Ok(AlbumScan {
        tracks,
        album: AlbumData {
            gain: album_gain,
            peak: album_peak,
            range: album_range,
        },
    })
}

/// Analyses a single flac file and writes its track `ReplayGain` tags.
///
/// Existing `ReplayGain` tags are removed before the new ones are written, so any
/// stale album tags left by an earlier run do not survive.
///
/// # Errors
///
/// Returns an error if the file fails to scan, or if its metadata cannot be
/// read back or saved.
pub fn tag_song(song_file: impl AsRef<Path>, config: &Config) -> Result<()> {
    let track_data = scan_file(&song_file, config)?;
    write_tags(song_file, &track_data, None, config)
}

/// Analyses a set of flac files as one album and writes their track and album
/// `ReplayGain` tags. An empty slice is a no-op.
///
/// Existing `ReplayGain` tags are removed before the new ones are written.
///
/// # Errors
///
/// Returns an error if the album fails to scan, or if any file's metadata
/// cannot be read back or saved. Tags are written one file at a time, so a
/// failure part way through leaves the earlier files already tagged.
pub fn tag_album(song_files: &[impl AsRef<Path> + Sync], config: &Config) -> Result<()> {
    if song_files.is_empty() {
        return Ok(());
    }

    let scan = scan_album(song_files, config)?;

    for (path, track_data) in song_files.iter().zip(scan.tracks.iter()) {
        write_tags(path, track_data, Some(&scan.album), config)?;
    }
    Ok(())
}

const REPLAYGAIN_KEYS: [&str; 7] = [
    "REPLAYGAIN_TRACK_GAIN",
    "REPLAYGAIN_TRACK_PEAK",
    "REPLAYGAIN_TRACK_RANGE",
    "REPLAYGAIN_ALBUM_GAIN",
    "REPLAYGAIN_ALBUM_PEAK",
    "REPLAYGAIN_ALBUM_RANGE",
    "REPLAYGAIN_REFERENCE_LOUDNESS",
];

fn write_tags(
    path: impl AsRef<Path>,
    track_data: &TrackData,
    album_data: Option<&AlbumData>,
    config: &Config,
) -> Result<()> {
    let mut tag = Tag::read_from_path(path)?;

    for key in REPLAYGAIN_KEYS {
        tag.remove_vorbis(key);
    }

    tag.set_vorbis(
        "REPLAYGAIN_TRACK_GAIN",
        vec![format!("{:.2} dB", track_data.gain)],
    );
    tag.set_vorbis(
        "REPLAYGAIN_TRACK_PEAK",
        vec![format!("{:.6}", track_data.peak)],
    );
    if let Some(range) = track_data.range {
        tag.set_vorbis("REPLAYGAIN_TRACK_RANGE", vec![format!("{range:.2} dB")]);
    }

    if let Some(album_data) = album_data {
        tag.set_vorbis(
            "REPLAYGAIN_ALBUM_GAIN",
            vec![format!("{:.2} dB", album_data.gain)],
        );
        tag.set_vorbis(
            "REPLAYGAIN_ALBUM_PEAK",
            vec![format!("{:.6}", album_data.peak)],
        );
        if let Some(range) = album_data.range {
            tag.set_vorbis("REPLAYGAIN_ALBUM_RANGE", vec![format!("{range:.2} dB")]);
        }
    }

    if config.write_reference_loudness {
        tag.set_vorbis(
            "REPLAYGAIN_REFERENCE_LOUDNESS",
            vec![format!("{:.2} LUFS", config.target_level)],
        );
    }

    tag.save()?;
    Ok(())
}

pub struct TrackData {
    gain: f64,
    peak: f64,
    range: Option<f64>,
    ebur128: EbuR128,
}

impl TrackData {
    #[must_use]
    pub fn gain(&self) -> f64 {
        self.gain
    }

    #[must_use]
    pub fn peak(&self) -> f64 {
        self.peak
    }

    #[must_use]
    pub fn range(&self) -> Option<f64> {
        self.range
    }
}

impl fmt::Debug for TrackData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackData")
            .field("gain", &self.gain)
            .field("peak", &self.peak)
            .field("range", &self.range)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AlbumData {
    gain: f64,
    peak: f64,
    range: Option<f64>,
}

impl AlbumData {
    #[must_use]
    pub fn gain(&self) -> f64 {
        self.gain
    }

    #[must_use]
    pub fn peak(&self) -> f64 {
        self.peak
    }

    #[must_use]
    pub fn range(&self) -> Option<f64> {
        self.range
    }
}

#[derive(Debug)]
pub struct AlbumScan {
    tracks: Vec<TrackData>,
    album: AlbumData,
}

impl AlbumScan {
    #[must_use]
    pub fn tracks(&self) -> &[TrackData] {
        &self.tracks
    }

    #[must_use]
    pub fn album(&self) -> &AlbumData {
        &self.album
    }
}

fn scan_file(path: impl AsRef<Path>, config: &Config) -> Result<TrackData> {
    let mut reader = FlacReader::open(path)?;

    let streaminfo = reader.streaminfo();

    let mut mode = Mode::I;
    if config.true_peak {
        mode = mode.union(Mode::TRUE_PEAK);
    } else {
        mode = mode.union(Mode::SAMPLE_PEAK);
    }
    if config.write_range {
        mode = mode.union(Mode::LRA);
    }

    let mut ebur128 = EbuR128::new(streaminfo.channels, streaminfo.sample_rate, mode)?;

    let shift = 32 - streaminfo.bits_per_sample;
    let buffer_capacity = usize::from(streaminfo.max_block_size) * streaminfo.channels as usize;

    let mut frame_reader = reader.blocks();
    let mut next_block = frame_reader.read_next_or_eof(Vec::with_capacity(buffer_capacity))?;
    let mut samples = Vec::with_capacity(buffer_capacity);

    while let Some(block) = next_block {
        samples.clear();
        for frame in 0..block.duration() {
            for channel in 0..block.channels() {
                samples.push(block.sample(channel, frame) << shift);
            }
        }

        ebur128.add_frames_i32(&samples)?;

        next_block = frame_reader.read_next_or_eof(block.into_buffer())?;
    }

    let loudness = ebur128.loudness_global()?;
    let peak = (0..streaminfo.channels)
        .map(|channel_index| {
            if config.true_peak {
                ebur128.true_peak(channel_index)
            } else {
                ebur128.sample_peak(channel_index)
            }
        })
        .try_fold(0.0f64, |a, b| b.map(|b| a.max(b)))?;
    let mut gain = config.target_level - loudness;
    if let Some(ceiling) = config.clipping_protection {
        gain = clipping_protection(peak, gain, ceiling);
    }
    let range = if config.write_range {
        Some(ebur128.loudness_range()?)
    } else {
        None
    };

    Ok(TrackData {
        gain,
        peak,
        range,
        ebur128,
    })
}

fn clipping_protection(peak: f64, gain: f64, ceiling: f64) -> f64 {
    gain.min(ceiling - 20. * peak.log10())
}
