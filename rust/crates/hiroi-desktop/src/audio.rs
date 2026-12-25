//! Word audio and Yomitan's fallback sounds (the Kotlin app's Audio.kt, which uses JavaFX's media
//! player): decoded by symphonia (MP3, Ogg Vorbis, WAV) and played by cpal on the default output
//! (ALSA, which PipeWire and PulseAudio take too), each sound on a thread of its own; a new one
//! stops the one playing. Text-to-speech is speech-dispatcher's `spd-say`, as in Kotlin.

use std::io::{self, Cursor};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as DecodeError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::paths::HostCommand;
use crate::{assets, paths, runtime};

/// Which sound plays: each one started takes the next number, and one whose number isn't the
/// latest stops
static PLAYING: AtomicU64 = AtomicU64::new(0);

/// Plays `audio` (MP3, Ogg Vorbis or WAV bytes) at `volume` percent
pub fn play(audio: Vec<u8>, volume: i32) {
    let number = PLAYING.fetch_add(1, Ordering::SeqCst) + 1;
    let spawned = std::thread::Builder::new().name("hiroi-audio".into()).spawn(move || {
        if let Err(error) = decode(&audio).and_then(|sound| output(&sound, volume, number)) {
            log::warn!("Can't play audio: {error}");
        }
    });
    if let Err(error) = spawned {
        log::warn!("Can't play audio: {error}");
    }
}

/// Yomitan's sound for no audio: "none", "click" or "bloop"
pub fn play_fallback(sound: &str, volume: i32) {
    if let Some(bytes) = assets::fallback_sound(sound) {
        play(bytes.to_vec(), volume);
    }
}

/// Says `text` in Japanese with spd-say; `on_failure` (on GTK's thread) if there's none or it fails
pub fn speak(text: &str, volume: i32, on_failure: Box<dyn FnOnce() + Send>) {
    if !paths::on_path("spd-say") {
        gtk::glib::MainContext::default().invoke(on_failure);
        return;
    }
    let text = text.to_owned();
    runtime::runtime().spawn(async move {
        let rate = ((volume - 50) * 2).clamp(-100, 100).to_string();
        let run = tokio::process::Command::new("spd-say")
            .host_environment()
            .args(["-w", "-l", "ja", "-i", &rate, "--", &text])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true)
            .status();
        let ok = matches!(tokio::time::timeout(Duration::from_secs(10), run).await, Ok(Ok(status)) if status.success());
        if !ok {
            gtk::glib::MainContext::default().invoke(on_failure);
        }
    });
}

/// A sound decoded: its samples interleaved, as f32
pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub channels: usize,
}

/// The extension a player would take `audio` for, by its first bytes (Kotlin's sniff)
fn extension(audio: &[u8]) -> &'static str {
    if audio.starts_with(b"OggS") {
        "ogg"
    } else if audio.len() > 12 && &audio[8..12] == b"WAVE" {
        "wav"
    } else {
        "mp3"
    }
}

pub fn decode(audio: &[u8]) -> io::Result<Sound> {
    let invalid = |it: DecodeError| io::Error::new(io::ErrorKind::InvalidData, it.to_string());
    let source = MediaSourceStream::new(Box::new(Cursor::new(audio.to_vec())), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(extension(audio));
    let probed = symphonia::default::get_probe()
        .format(&hint, source, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(invalid)?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|it| it.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| io::Error::other("no audio in it"))?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(invalid)?;
    let mut sound = Sound {
        samples: Vec::new(),
        rate: track.codec_params.sample_rate.unwrap_or(44_100),
        channels: track.codec_params.channels.map(|it| it.count()).unwrap_or(1),
    };
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(DecodeError::IoError(error)) if error.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(DecodeError::ResetRequired) => break,
            Err(error) => return Err(invalid(error)),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                sound.rate = spec.rate;
                sound.channels = spec.channels.count();
                let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                buffer.copy_interleaved_ref(decoded);
                sound.samples.extend_from_slice(buffer.samples());
            }
            // A frame that's broken is passed over, as players do
            Err(DecodeError::DecodeError(_)) => continue,
            Err(error) => return Err(invalid(error)),
        }
    }
    if sound.samples.is_empty() {
        return Err(io::Error::other("no audio in it"));
    }
    Ok(sound)
}

/// `sound` resampled to `rate` and `channels` (linear, enough for a word), at `volume` percent
pub fn convert(sound: &Sound, rate: u32, channels: usize, volume: i32) -> Vec<f32> {
    let gain = volume.clamp(0, 100) as f32 / 100.0;
    let frames = sound.samples.len() / sound.channels.max(1);
    let out_frames = (frames as u64 * u64::from(rate) / u64::from(sound.rate.max(1))) as usize;
    let mut out = Vec::with_capacity(out_frames * channels);
    let sample = |frame: usize, channel: usize| -> f32 {
        let c = channel.min(sound.channels - 1);
        sound.samples.get(frame * sound.channels + c).copied().unwrap_or(0.0)
    };
    for i in 0..out_frames {
        let at = i as f64 * f64::from(sound.rate) / f64::from(rate);
        let frame = at as usize;
        let t = (at - frame as f64) as f32;
        for channel in 0..channels {
            // Mono goes to every channel; more channels than the output has are left out
            let a = sample(frame, channel);
            let b = if frame + 1 < frames { sample(frame + 1, channel) } else { a };
            out.push((a + (b - a) * t) * gain);
        }
    }
    out
}

/// Plays `sound` on the default output until it ends or another sound starts
fn output(sound: &Sound, volume: i32, number: u64) -> io::Result<()> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| io::Error::other("no audio output"))?;
    let supported = device.default_output_config().map_err(io::Error::other)?;
    let config = supported.config();
    let channels = usize::from(config.channels);
    let samples = Arc::new(convert(sound, config.sample_rate, channels, volume));
    let at = Arc::new(Mutex::new(0usize));
    let total = samples.len();
    let error = |it: cpal::Error| log::warn!("Audio output failed: {it}");
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => {
            let (samples, at) = (samples.clone(), at.clone());
            device.build_output_stream::<f32, _, _>(config, move |out: &mut [f32], _| fill(out, &samples, &at, |it| it), error, None)
        }
        cpal::SampleFormat::I16 => {
            let (samples, at) = (samples.clone(), at.clone());
            device.build_output_stream::<i16, _, _>(
                config,
                move |out: &mut [i16], _| fill(out, &samples, &at, |it| (it.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16),
                error,
                None,
            )
        }
        cpal::SampleFormat::I32 => {
            let (samples, at) = (samples.clone(), at.clone());
            device.build_output_stream::<i32, _, _>(
                config,
                move |out: &mut [i32], _| {
                    fill(out, &samples, &at, |it| {
                        (f64::from(it.clamp(-1.0, 1.0)) * f64::from(i32::MAX)) as i32
                    })
                },
                error,
                None,
            )
        }
        other => {
            return Err(io::Error::other(format!(
                "the audio output takes {other:?}, which Hiroi doesn't write"
            )));
        }
    }
    .map_err(io::Error::other)?;
    stream.play().map_err(io::Error::other)?;
    // Until it's all out (and a little more, for the device's buffer), or another sound starts
    loop {
        std::thread::sleep(Duration::from_millis(20));
        let done = *at.lock().unwrap_or_else(|it| it.into_inner()) >= total;
        if PLAYING.load(Ordering::SeqCst) != number {
            break;
        }
        if done {
            std::thread::sleep(Duration::from_millis(200));
            break;
        }
    }
    Ok(())
}

fn fill<T: Default + Copy>(out: &mut [T], samples: &[f32], at: &Mutex<usize>, sample: impl Fn(f32) -> T) {
    let mut at = at.lock().unwrap_or_else(|it| it.into_inner());
    for slot in out.iter_mut() {
        *slot = samples.get(*at).map(|&it| sample(it)).unwrap_or_default();
        *at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_sounds_decode() {
        for name in ["click", "bloop"] {
            let sound = decode(assets::fallback_sound(name).unwrap()).unwrap();
            assert!(sound.rate > 0 && sound.channels > 0, "{name}");
            assert!(sound.samples.len() > 1000, "{name}: {} samples", sound.samples.len());
        }
        assert!(decode(b"not a sound").is_err());
    }

    #[test]
    fn sounds_are_resampled_and_mixed_to_the_output() {
        let sound = Sound {
            samples: vec![0.0, 1.0, 0.0, 1.0],
            rate: 2,
            channels: 1,
        };
        let out = convert(&sound, 4, 2, 50);
        assert_eq!(out.len(), 16);
        assert_eq!(&out[..6], &[0.0, 0.0, 0.25, 0.25, 0.5, 0.5]);
    }
}
