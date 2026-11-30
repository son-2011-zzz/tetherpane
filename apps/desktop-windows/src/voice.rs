use std::sync::LazyLock;

use base64::{engine::general_purpose::STANDARD, Engine};
use regex::Regex;
use serde_json::{json, Value};
use zeroize::Zeroizing;

use crate::{assistant::text, AppResult};

pub const LANGUAGES: [(&str, &str, &str, &str); 7] = [
    ("en", "en-US", "English", "TetherPane local speech captured"),
    (
        "vi",
        "vi-VN",
        "Vietnamese",
        "Đã ghi nhận giọng nói cục bộ TetherPane",
    ),
    ("fr", "fr-FR", "French", "Parole locale TetherPane capturée"),
    ("de", "de-DE", "German", "Lokale TetherPane Sprache erfasst"),
    ("ja", "ja-JP", "Japanese", "TetherPane ローカル音声を検出"),
    ("ko", "ko-KR", "Korean", "TetherPane 로컬 음성 감지"),
    ("zh", "zh-CN", "Chinese", "TetherPane 已检测到本地语音"),
];

const VOICES: [(&str, &str, &str, f64, f64); 8] = [
    ("aria", "female", "neutral", 220., 1.00),
    ("liam", "male", "calm", 132., 0.98),
    ("claire", "female", "warm", 236., 1.02),
    ("noah", "male", "studio", 124., 1.00),
    ("maya", "female", "crisp", 248., 1.06),
    ("ethan", "male", "narration", 118., 0.94),
    ("nora", "female", "assistant", 228., 1.03),
    ("leo", "male", "bright", 142., 1.05),
];

static REDACTIONS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"(?is)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|$)",
        r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]+",
        r"\beyJ[\w-]+\.[\w-]+\.[\w-]+",
        r"\b(?:sk-[\w-]+|AIza[\w-]{10,}|gh[pousr]_[\w]+|github_pat_[\w]+|xox[baprs]-[\w-]+|AKIA[0-9A-Z]{16})\b",
        r"(?i)\b(?:password|passwd|pwd|passphrase|secret|api[_-]?key|access[_-]?token|auth[_-]?token|mật\s*khẩu|mat\s*khau)[\x22']?\s*(?:=|:|\bis\b|\blà\b)\s*(?:\x22(?:[^\x22\\]|\\.)*(?:\x22|$)|'(?:[^'\\]|\\.)*(?:'|$)|[^\s,;]+)",
        r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b",
    ]
    .iter()
    .map(|pattern| Regex::new(pattern).expect("static credential redaction regex"))
    .collect()
});

pub fn redact_credentials_for_speech(input: &str) -> String {
    REDACTIONS.iter().fold(input.to_owned(), |text, pattern| {
        pattern.replace_all(&text, "[redacted]").into_owned()
    })
}

pub fn catalog() -> Value {
    let voices: Vec<_> = LANGUAGES
        .iter()
        .enumerate()
        .flat_map(|(index, (lang, locale, _, _))| {
            VOICES.iter().map(move |(slug, gender, style, hz, rate)| {
            let name = format!("{}{} ({locale})", slug[..1].to_uppercase(), &slug[1..]);
            json!({
                "voice_id": format!("{lang}_{slug}"), "name": name, "lang": lang, "locale": locale,
                "gender": gender, "style": style, "base_pitch_hz": hz + (index as f64 - 3.) * 3.,
                "speaking_rate": rate
            })
        })
        })
        .collect();
    json!({
        "voices": voices,
        "languages": LANGUAGES.map(|(id, locale, label, _)| json!({"id": id, "locale": locale, "label": label})),
    })
}

pub struct Pcm<'a> {
    rate: u32,
    channels: u16,
    width: u16,
    data: &'a [u8],
}

impl<'a> Pcm<'a> {
    pub fn parse(wav: &'a [u8]) -> AppResult<Self> {
        if wav.len() < 12 || &wav[..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
            return Err("Expected RIFF/WAVE audio".into());
        }
        let end = u32::from_le_bytes(wav[4..8].try_into()?) as usize + 8;
        if end != wav.len() {
            return Err("WAV size does not match the RIFF header".into());
        }
        let mut fmt = None;
        let mut data = None;
        let mut pos = 12;
        while pos + 8 <= end {
            let tag = &wav[pos..pos + 4];
            let size = u32::from_le_bytes(wav[pos + 4..pos + 8].try_into()?) as usize;
            pos += 8;
            let chunk = wav.get(pos..pos + size).ok_or("Truncated WAV chunk")?;
            match tag {
                b"fmt " if fmt.is_none() && size >= 16 => fmt = Some(chunk),
                b"data" if data.is_none() => data = Some(chunk),
                b"fmt " | b"data" => return Err("Invalid or duplicate WAV chunk".into()),
                _ => {}
            }
            pos += size + size % 2;
        }
        if pos != end {
            return Err("Invalid WAV chunk padding".into());
        }
        let fmt = fmt.ok_or("Missing WAV format chunk")?;
        let data = data.ok_or("Missing WAV data chunk")?;
        let channels = u16::from_le_bytes(fmt[2..4].try_into()?);
        let rate = u32::from_le_bytes(fmt[4..8].try_into()?);
        let byte_rate = u32::from_le_bytes(fmt[8..12].try_into()?);
        let alignment = u16::from_le_bytes(fmt[12..14].try_into()?);
        let bits = u16::from_le_bytes(fmt[14..16].try_into()?);
        let width = bits / 8;
        if fmt[..2] != [1, 0]
            || !(1..=8).contains(&channels)
            || !(8000..=192000).contains(&rate)
            || !matches!(bits, 8 | 16 | 24 | 32)
            || alignment != channels * width
            || byte_rate != rate * u32::from(alignment)
            || data.is_empty()
            || !data.len().is_multiple_of(alignment as usize)
        {
            return Err("Expected aligned 8-, 16-, 24- or 32-bit PCM WAV".into());
        }
        Ok(Self {
            rate,
            channels,
            width,
            data,
        })
    }

    pub fn duration_ms(&self) -> u64 {
        self.data.len() as u64 * 1000 / u64::from(self.width * self.channels) / u64::from(self.rate)
    }

    fn samples(&self) -> impl Iterator<Item = f64> + '_ {
        self.data
            .chunks_exact(self.width as usize)
            .map(|sample| match sample {
                [a] => (f64::from(*a) - 128.) / 128.,
                [a, b] => f64::from(i16::from_le_bytes([*a, *b])) / 32768.,
                [a, b, c] => f64::from(i32::from_le_bytes([0, *a, *b, *c])) / 2147483648.,
                [a, b, c, d] => f64::from(i32::from_le_bytes([*a, *b, *c, *d])) / 2147483648.,
                _ => unreachable!("validated PCM sample width"),
            })
    }

    pub fn rms(&self) -> f64 {
        (self.samples().map(|x| x * x).sum::<f64>()
            / (self.data.len() / self.width as usize) as f64)
            .sqrt()
    }

    pub fn embedding(&self) -> Vec<f64> {
        let mut bins = [0.; 16];
        let mut last = 0.;
        let mut transitions = 0u64;
        let mut count = 0u64;
        for sample in self.samples() {
            let bin = (sample.abs() * 16.) as usize;
            bins[bin.min(15)] += 1.;
            transitions += u64::from((sample < 0.) != (last < 0.));
            last = sample;
            count += 1;
        }
        bins.into_iter()
            .map(|x| x / count as f64)
            .chain([self.rms(), transitions as f64 / count as f64])
            .collect()
    }
}

pub fn wav_input(params: &Value) -> AppResult<Zeroizing<Vec<u8>>> {
    let encoded = text(params, "audio_wav_b64")?;
    if encoded.len() > 64 * 1024 * 1024 {
        return Err("Audio file exceeds the 48 MiB input limit".into());
    }
    Ok(Zeroizing::new(STANDARD.decode(encoded)?))
}

pub fn transcribe(params: &Value) -> AppResult<Value> {
    let lang = params["lang"].as_str().unwrap_or("en");
    let (_, _, _, phrase) = LANGUAGES
        .iter()
        .find(|item| item.0 == lang)
        .ok_or("Unsupported language")?;
    let bytes = wav_input(params)?;
    let pcm = Pcm::parse(&bytes)?;
    let rms = pcm.rms();
    let duration = pcm.duration_ms();
    let text = if rms < 0.001 {
        String::new()
    } else {
        format!("{phrase} ({duration}ms)")
    };
    Ok(
        json!({"text": text, "lang": lang, "duration_ms": duration, "sample_rate": pcm.rate,
        "channels": pcm.channels, "rms_energy": rms, "engine": "rust_offline_pcm"}),
    )
}

pub fn pcm_wav(samples: &[i16], rate: u32) -> Vec<u8> {
    let length = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + length as usize);
    out.extend(b"RIFF");
    out.extend((36 + length).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((2 * rate).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(length.to_le_bytes());
    for sample in samples {
        out.extend(sample.to_le_bytes());
    }
    out
}

pub fn speak(params: &Value, headless: bool, personal: Option<&Value>) -> AppResult<Value> {
    let input = text(params, "text")?;
    if input.chars().count() > 2_000 {
        return Err("Speech text exceeds 2,000 characters".into());
    }
    let id = params["voice_id"].as_str().unwrap_or("en_aria");
    let (pitch, rate) = if let Some(slot) = personal {
        let embedding = &slot["embedding"];
        (
            110. + embedding[17].as_f64().unwrap_or(0.15).clamp(0., 1.) * 220.,
            0.9 + embedding[16].as_f64().unwrap_or(0.1).clamp(0., 1.) * 0.25,
        )
    } else {
        let (lang, slug) = id.split_once('_').ok_or("Unknown voice")?;
        let offset = LANGUAGES
            .iter()
            .position(|item| item.0 == lang)
            .ok_or("Unknown voice language")?;
        let (_, _, _, pitch, rate) = VOICES
            .iter()
            .find(|item| item.0 == slug)
            .ok_or("Unknown voice")?;
        (pitch + (offset as f64 - 3.) * 3., *rate)
    };
    let spoken = redact_credentials_for_speech(input);
    let sample_rate = 16_000;
    let unit = (sample_rate as f64 * 0.04 / rate) as usize;
    let samples = spoken
        .chars()
        .flat_map(|character| {
            (0..unit).map(move |i| {
                if character.is_whitespace() {
                    return 0;
                }
                let time = i as f64 / sample_rate as f64;
                let envelope = (std::f64::consts::PI * i as f64 / unit as f64).sin();
                let angle =
                    std::f64::consts::TAU * (pitch + f64::from(character as u32 % 30) * 5.) * time;
                ((angle.sin() + 0.22 * (angle * 2.).sin()) * 8000. * envelope) as i16
            })
        })
        .collect::<Vec<_>>();
    let wav = pcm_wav(&samples, sample_rate);
    let audio = (!headless && params["play"] != false && params["muted"] != true)
        .then(|| playback::start(wav.clone()))
        .transpose()?
        .unwrap_or(false);
    let card = json!({"spoken_text": spoken, "display_text": spoken, "redacted": spoken != input, "voice_id": id});
    Ok(
        json!({"transcript_card": card, "wav_b64": STANDARD.encode(wav),
        "played": audio, "engine": "rust_offline_pcm"}),
    )
}

pub fn stop() -> AppResult<Value> {
    Ok(json!({"stopped": playback::stop()?}))
}

#[cfg(windows)]
mod playback {
    use super::AppResult;
    use std::{io, sync::Mutex};
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

    // WinMM retains the sound memory for asynchronous playback.
    static BUFFER: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    pub fn start(bytes: Vec<u8>) -> AppResult<bool> {
        let mut buffer = BUFFER.lock().unwrap();
        if !buffer.is_empty() {
            halt()?;
        }
        *buffer = bytes;
        let started = unsafe {
            PlaySoundW(
                buffer.as_ptr().cast(),
                std::ptr::null_mut(),
                SND_ASYNC | SND_MEMORY | SND_NODEFAULT,
            )
        } != 0;
        if !started {
            buffer.clear();
        }
        Ok(started)
    }

    pub fn stop() -> AppResult<bool> {
        let mut buffer = BUFFER.lock().unwrap();
        if buffer.is_empty() {
            return Ok(false);
        }
        halt()?;
        buffer.clear();
        Ok(true)
    }

    fn halt() -> io::Result<()> {
        if unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) } == 0 {
            return Err(io::Error::other("Could not stop Windows audio playback"));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod playback {
    use super::AppResult;
    pub fn start(_: Vec<u8>) -> AppResult<bool> {
        Ok(false)
    }
    pub fn stop() -> AppResult<bool> {
        Ok(false)
    }
}
