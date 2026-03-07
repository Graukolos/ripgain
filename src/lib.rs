use std::path::Path;

use anyhow::Result;
use claxon::FlacReader;
use ebur128::{EbuR128, Mode};
use metaflac::Tag;
use rayon::prelude::*;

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

pub fn tag_song(song_file: impl AsRef<Path>, config: &Config) -> Result<()> {
    let track_data = scan_file(&song_file, config)?;
    let mut tag = Tag::read_from_path(song_file)?;
    tag.set_vorbis(
        "REPLAYGAIN_TRACK_GAIN",
        vec![format!("{:.2} dB", track_data.gain)],
    );
    tag.set_vorbis(
        "REPLAYGAIN_TRACK_PEAK",
        vec![format!("{:.6}", track_data.peak)],
    );
    if config.write_range {
        tag.set_vorbis(
            "REPLAYGAIN_TRACK_RANGE",
            vec![format!("{:.2} dB", track_data.range)],
        );
    }
    if config.write_reference_loudness {
        tag.set_vorbis("REPLAYGAIN_REFERENCE_LOUDNESS", vec![format!("23.00 LUFS")]);
    }
    tag.save()?;
    Ok(())
}

pub fn tag_album(song_files: &[impl AsRef<Path> + Sync], config: &Config) -> Result<()> {
    let track_data: Result<Vec<TrackData>> = song_files
        .par_iter()
        .map(|file| scan_file(file, config))
        .collect();
    let track_data = track_data?;

    let album_peak = track_data
        .iter()
        .map(|track_data| track_data.peak)
        .fold(0.0f64, |a, b| a.max(b));
    let album_loudness =
        EbuR128::loudness_global_multiple(track_data.iter().map(|track_data| &track_data.ebur128))?;
    let mut album_gain = config.target_level - album_loudness;
    if let Some(ceiling) = config.clipping_protection {
        album_gain = clipping_protection(album_peak, album_gain, ceiling)
    }

    let album_range = if config.write_range {
        EbuR128::loudness_range_multiple(track_data.iter().map(|track_data| &track_data.ebur128))?
    } else {
        0.
    };

    for (path, track_data) in song_files.iter().zip(track_data.iter()) {
        let mut tag = Tag::read_from_path(path)?;
        tag.set_vorbis(
            "REPLAYGAIN_TRACK_GAIN",
            vec![format!("{:.2} dB", track_data.gain)],
        );
        tag.set_vorbis(
            "REPLAYGAIN_ALBUM_GAIN",
            vec![format!("{:.2} dB", album_gain)],
        );
        tag.set_vorbis(
            "REPLAYGAIN_TRACK_PEAK",
            vec![format!("{:.6}", track_data.peak)],
        );
        tag.set_vorbis("REPLAYGAIN_ALBUM_PEAK", vec![format!("{:.6}", album_peak)]);
        if config.write_range {
            tag.set_vorbis(
                "REPLAYGAIN_TRACK_RANGE",
                vec![format!("{:.2} dB", track_data.range)],
            );
            tag.set_vorbis(
                "REPLAYGAIN_ALBUM_RANGE",
                vec![format!("{:.2} dB", album_range)],
            );
        }
        if config.write_reference_loudness {
            tag.set_vorbis("REPLAYGAIN_REFERENCE_LOUDNESS", vec![format!("23.00 LUFS")]);
        }
        tag.save()?;
    }
    Ok(())
}

struct TrackData {
    pub gain: f64,
    pub peak: f64,
    pub range: f64,
    pub ebur128: EbuR128,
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

    let mut frame_reader = reader.blocks();
    let mut next_block =
        frame_reader.read_next_or_eof(Vec::with_capacity(streaminfo.max_block_size.into()))?;
    let mut samples = Vec::with_capacity(streaminfo.max_block_size.into());

    while let Some(block) = next_block {
        samples.clear();
        for (left, right) in block.stereo_samples() {
            samples
                .push(f64::from(left) / f64::from(i32::MAX >> (32 - streaminfo.bits_per_sample)));
            samples
                .push(f64::from(right) / f64::from(i32::MAX >> (32 - streaminfo.bits_per_sample)));
        }

        ebur128.add_frames_f64(&samples)?;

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
        gain = clipping_protection(peak, gain, ceiling)
    }
    let range = if config.write_range {
        ebur128.loudness_range()?
    } else {
        0.
    };

    Ok(TrackData {
        gain,
        peak,
        range,
        ebur128,
    })
}

fn clipping_protection(peak: f64, gain: f64, ceiling: f64) -> f64 {
    let tgain = 10f64.powf(gain / 20.) * peak;
    let tpeak = 10f64.powf(ceiling / 20.);
    let will_clip = tgain > tpeak;

    if will_clip {
        gain - ((tgain / tgain.min(tpeak)).log10() * 20.)
    } else {
        gain
    }
}
