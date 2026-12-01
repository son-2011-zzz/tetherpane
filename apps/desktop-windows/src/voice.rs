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

pub async fn transcribe_live(
    client: &reqwest::Client,
    brain: &crate::automation::BrainConfig,
    api_key: Option<&str>,
    p: &Value,
    headless: bool,
) -> AppResult<Value> {
    if headless {
        return transcribe(p);
    }
    let lang = p["lang"].as_str().unwrap_or("en");
    if !LANGUAGES.iter().any(|item| item.0 == lang) {
        return Err("Unsupported language".into());
    }
    let bytes = wav_input(p)?;
    let pcm = Pcm::parse(&bytes)?;
    let rms = pcm.rms();
    let duration = pcm.duration_ms();
    let mut result = json!({"text": "", "lang": lang, "duration_ms": duration,
        "sample_rate": pcm.rate, "channels": pcm.channels, "rms_energy": rms,
        "engine": "rust_offline_pcm"});
    if rms < 0.001 {
        return Ok(result);
    }
    let provider = brain.provider.as_str();
    let env_key = if brain.source == "byok" && api_key.is_none() {
        let variable = match provider {
            "openai" => Some("OPENAI_API_KEY"),
            "gemini" => Some("GEMINI_API_KEY"),
            _ => None,
        };
        variable
            .and_then(|name| std::env::var(name).ok())
            .map(Zeroizing::new)
    } else {
        None
    };
    let cloud = api_key
        .or(env_key.as_deref().map(String::as_str))
        .filter(|key| brain.source == "byok" && !key.trim().is_empty());
    let hint = p["hint_text"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let (caption, engine) = if let Some(key) =
        cloud.filter(|_| matches!(provider, "openai" | "gemini"))
    {
        brain.validate()?;
        (
            cloud_transcribe(client, brain, key, lang, &bytes).await?,
            "cloud_byok_stt",
        )
    } else if let Some(hint) = hint {
        (
            hint.chars().take(16_000).collect(),
            "webspeech_with_pcm_metrics",
        )
    } else {
        #[cfg(windows)]
        let native = {
            let lang = lang.to_owned();
            match tokio::task::spawn_blocking(move || native::transcribe(&lang, &bytes)).await? {
                Ok(text) => Some(text),
                Err(error) => {
                    tracing::debug!(%error, "Windows dictation unavailable");
                    None
                }
            }
        };
        #[cfg(not(windows))]
        let native: Option<String> = None;
        match native.filter(|value| !value.trim().is_empty()) {
            Some(text) => (text, "windows_sapi"),
            None => (format!("Speech captured ({duration}ms) — configure an OpenAI or Gemini key for cloud transcription"), "rust_offline_pcm"),
        }
    };
    result["text"] = json!(redact_credentials_for_speech(caption.trim()));
    result["engine"] = json!(engine);
    Ok(result)
}

async fn cloud_transcribe(
    client: &reqwest::Client,
    brain: &crate::automation::BrainConfig,
    key: &str,
    lang: &str,
    wav: &[u8],
) -> AppResult<String> {
    let request = if brain.provider == "openai" {
        if wav.len() > 25_000_000 {
            return Err("OpenAI transcription audio must be at most 25 MB".into());
        }
        let file = reqwest::multipart::Part::bytes(wav.to_vec())
            .file_name("speech.wav")
            .mime_str("audio/wav")?;
        let form = reqwest::multipart::Form::new()
            .part("file", file)
            .text("model", "whisper-1")
            .text("language", lang.to_owned());
        client
            .post("https://api.openai.com/v1/audio/transcriptions")
            .bearer_auth(key)
            .multipart(form)
    } else {
        // Gemini's inline request limit includes base64 expansion and the prompt.
        if wav.len() > 14_999_000 {
            return Err("Gemini inline transcription requires a smaller WAV file".into());
        }
        let model = if brain.model.is_empty() {
            "gemini-2.5-flash"
        } else {
            &brain.model
        };
        client
            .post(format!(
                "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
            ))
            .header("x-goog-api-key", key)
            .json(&json!({"contents": [{"parts": [
                {"text": "Transcribe the speech verbatim. Return only the spoken text."},
                {"inlineData": {"mimeType": "audio/wav", "data": STANDARD.encode(wav)}}
            ]}]}))
    };
    let data: Value = request.send().await?.error_for_status()?.json().await?;
    if brain.provider == "openai" {
        Ok(text(&data, "text")?.to_owned())
    } else {
        let parts = data["candidates"][0]["content"]["parts"]
            .as_array()
            .ok_or("Gemini returned no transcription")?;
        Ok(parts
            .iter()
            .filter(|part| part["thought"] != true)
            .filter_map(|part| part["text"].as_str())
            .collect())
    }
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

pub fn greeting(lang: &str) -> &'static str {
    match lang {
        "vi" => "Xin chào, TetherPane đã sẵn sàng hỗ trợ bạn.",
        "fr" => "Bonjour, TetherPane est prêt à vous aider.",
        "de" => "Hallo, TetherPane ist bereit.",
        "ja" => "こんにちは、TetherPane の準備ができました。",
        "ko" => "안녕하세요, TetherPane가 준비되었습니다.",
        "zh" => "你好，TetherPane 已准备就绪。",
        _ => "Hello, TetherPane is ready to assist you.",
    }
}

pub fn speak(params: &Value, headless: bool, personal: Option<&Value>) -> AppResult<Value> {
    let input = text(params, "text")?;
    if input.chars().count() > 2_000 {
        return Err("Speech text exceeds 2,000 characters".into());
    }
    let id = params["voice_id"].as_str().unwrap_or("en_aria");
    let (lang, gender, pitch, rate, system_id) = if let Some(slot) = personal {
        let embedding = &slot["embedding"];
        (
            slot["lang"].as_str().unwrap_or("en"),
            "",
            110. + embedding[17].as_f64().unwrap_or(0.15).clamp(0., 1.) * 220.,
            0.9 + embedding[16].as_f64().unwrap_or(0.1).clamp(0., 1.) * 0.25,
            None,
        )
    } else {
        let catalog_voice = id.split_once('_').and_then(|(lang, slug)| {
            let offset = LANGUAGES.iter().position(|item| item.0 == lang)?;
            let (_, gender, _, pitch, rate) = VOICES.iter().find(|item| item.0 == slug)?;
            Some((
                lang,
                *gender,
                pitch + (offset as f64 - 3.) * 3.,
                *rate,
                None,
            ))
        });
        match catalog_voice {
            Some(voice) => voice,
            None if headless => return Err("Unknown voice".into()),
            None => (
                params["lang"].as_str().unwrap_or("en"),
                "",
                200.,
                1.,
                Some(id),
            ),
        }
    };
    let spoken = redact_credentials_for_speech(input);
    #[cfg(windows)]
    let native = if headless {
        None
    } else {
        match native::synthesize(&spoken, lang, gender, pitch, rate, system_id) {
            Ok(speech) => Some(speech),
            Err(error) => {
                tracing::debug!(%error, "Windows speech synthesis unavailable");
                None
            }
        }
    };
    #[cfg(not(windows))]
    let native: Option<(Vec<u8>, String, bool)> = {
        let _ = (lang, gender, system_id);
        None
    };
    let (wav, voice_name, matched, engine) = match native {
        Some((wav, name, matched)) => (wav, name, matched, "windows_winrt_speech"),
        None => (
            offline_speech(&spoken, pitch, rate, headless),
            id.to_owned(),
            false,
            "rust_offline_pcm",
        ),
    };
    let audio = (!headless && params["play"] != false && params["muted"] != true)
        .then(|| playback::start(wav.clone()))
        .transpose()?
        .unwrap_or(false);
    let card = json!({"spoken_text": spoken, "display_text": spoken, "redacted": spoken != input, "voice_id": id});
    let duration_ms = Pcm::parse(&wav).map_or(0, |pcm| pcm.duration_ms());
    let mut result = json!({"transcript_card": card, "wav_b64": STANDARD.encode(wav),
        "duration_ms": duration_ms, "played": audio, "engine": engine});
    if !headless {
        result["native_lang_matched"] = json!(matched);
        result["voice_name"] = json!(voice_name);
    }
    Ok(result)
}

fn offline_speech(spoken: &str, pitch: f64, rate: f64, headless: bool) -> Vec<u8> {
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
                let mut signal = angle.sin() + 0.22 * (angle * 2.).sin();
                if !headless {
                    signal += 0.08 * (angle * 3.).sin() + 0.035 * (angle * 4.).sin();
                }
                (signal * 8000. * envelope) as i16
            })
        })
        .collect::<Vec<_>>();
    pcm_wav(&samples, sample_rate)
}

pub fn system_voices(headless: bool) -> AppResult<Value> {
    let (voices, microphones) = if headless {
        (
            json!([
                {"id": "fixture-en", "name": "English fixture", "lang": "en-US", "gender": "female"},
                {"id": "fixture-vi", "name": "Vietnamese fixture", "lang": "vi-VN", "gender": "male"}
            ]),
            0,
        )
    } else {
        #[cfg(windows)]
        {
            (Value::Array(native::voices()?), mic_devices())
        }
        #[cfg(not(windows))]
        {
            return Err("Native speech synthesis requires Windows".into());
        }
    };
    Ok(
        json!({"system_voices": voices, "voices": voices, "catalog": catalog(),
        "mic_devices": microphones}),
    )
}

#[cfg(windows)]
pub(crate) fn mic_devices() -> u32 {
    unsafe { windows_sys::Win32::Media::Audio::waveInGetNumDevs() }
}

pub fn stop() -> AppResult<Value> {
    Ok(json!({"stopped": playback::stop()?}))
}

#[cfg(windows)]
mod native {
    use super::*;
    use windows::{
        core::{w, Interface, GUID, HSTRING, PCWSTR, PWSTR},
        Media::SpeechSynthesis::{SpeechSynthesizer, VoiceGender, VoiceInformation},
        Storage::Streams::DataReader,
        Win32::{
            Media::{Audio::WAVEFORMATEX, Speech::*},
            System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
            UI::Shell::SHCreateMemStream,
        },
    };

    fn gender(voice: &VoiceInformation) -> windows::core::Result<&'static str> {
        Ok(if voice.Gender()? == VoiceGender::Female {
            "female"
        } else {
            "male"
        })
    }

    pub fn voices() -> AppResult<Vec<Value>> {
        crate::winrt(|| {
            let voices = SpeechSynthesizer::AllVoices()?;
            voices
                .into_iter()
                .map(|voice| {
                    Ok(json!({
                        "id": voice.Id()?.to_string(), "name": voice.DisplayName()?.to_string(),
                        "lang": voice.Language()?.to_string(), "gender": gender(&voice)?
                    }))
                })
                .collect()
        })
    }

    pub fn synthesize(
        spoken: &str,
        lang: &str,
        preferred: &str,
        pitch: f64,
        rate: f64,
        system_id: Option<&str>,
    ) -> AppResult<(Vec<u8>, String, bool)> {
        crate::winrt(|| {
            let speaker = SpeechSynthesizer::new()?;
            let voices: Vec<_> = SpeechSynthesizer::AllVoices()
                .into_iter()
                .flatten()
                .collect();
            let primary = lang.split('-').next().unwrap_or(lang);
            let matches_language = |locale: &str| {
                locale
                    .split('-')
                    .next()
                    .is_some_and(|part| part.eq_ignore_ascii_case(primary))
            };
            let selected = system_id
                .and_then(|id| {
                    voices
                        .iter()
                        .find(|voice| voice.Id().is_ok_and(|value| value.to_string() == id))
                        .or_else(|| {
                            voices.iter().find(|voice| {
                                voice
                                    .DisplayName()
                                    .is_ok_and(|value| value.to_string() == id)
                            })
                        })
                })
                .or_else(|| {
                    let mut matching = voices.iter().filter(|voice| {
                        voice
                            .Language()
                            .is_ok_and(|locale| matches_language(&locale.to_string()))
                    });
                    let first = matching.next()?;
                    if preferred.is_empty() || gender(first).ok() == Some(preferred) {
                        Some(first)
                    } else {
                        matching
                            .find(|voice| gender(voice).ok() == Some(preferred))
                            .or(Some(first))
                    }
                });
            let voice = match selected {
                Some(voice) => voice.clone(),
                None => SpeechSynthesizer::DefaultVoice()?,
            };
            speaker.SetVoice(&voice)?;
            let name = voice.DisplayName()?.to_string();
            let locale = voice.Language()?.to_string();
            let matched = matches_language(&locale);
            let escaped = spoken
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let rate = (rate - 1.) * 100.;
            let pitch = (pitch / 180. - 1.) * 45.;
            let ssml = format!(
                "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{locale}'><prosody rate='{rate:+.0}%' pitch='{pitch:+.0}%'>{escaped}</prosody></speak>"
            );
            let stream = speaker
                .SynthesizeSsmlToStreamAsync(&HSTRING::from(ssml))
                .and_then(|operation| operation.get())
                .or_else(|_| {
                    speaker
                        .SynthesizeTextToStreamAsync(&HSTRING::from(spoken))?
                        .get()
                })?;
            let size = u32::try_from(stream.Size()?)?;
            if !(44..=32 * 1024 * 1024).contains(&size) {
                return Err("Windows synthesized an unsupported WAV size".into());
            }
            let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            if reader.LoadAsync(size)?.get()? != size {
                return Err("Windows returned incomplete speech audio".into());
            }
            let mut bytes = vec![0; size as usize];
            reader.ReadBytes(&mut bytes)?;
            Ok((bytes, name, matched))
        })
    }

    pub fn transcribe(lang: &str, wav: &[u8]) -> AppResult<String> {
        use std::time::{Duration, Instant};
        use windows_sys::Win32::{
            Foundation::WAIT_OBJECT_0, System::Threading::WaitForSingleObject,
        };
        const SPDFID_WAVE_FORMAT_EX: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);

        let language = match lang {
            "en" => 0x409,
            "vi" => 0x42a,
            "fr" => 0x40c,
            "de" => 0x407,
            "ja" => 0x411,
            "ko" => 0x412,
            "zh" => 0x804,
            _ => return Err("Unsupported dictation language".into()),
        };
        let pcm = Pcm::parse(wav)?;
        crate::winrt(|| unsafe {
            let token = recognizer_token(language)?;
            let recognizer: ISpRecognizer =
                CoCreateInstance(&SpInprocRecognizer, None, CLSCTX_INPROC_SERVER)?;
            recognizer.SetRecognizer(&token)?;
            recognizer.SetRecoState(SPRST_INACTIVE)?;
            let input =
                SHCreateMemStream(Some(pcm.data)).ok_or("Could not open PCM memory stream")?;
            let block = pcm.width * pcm.channels;
            let format = WAVEFORMATEX {
                wFormatTag: 1,
                nChannels: pcm.channels,
                nSamplesPerSec: pcm.rate,
                nAvgBytesPerSec: pcm.rate * u32::from(block),
                nBlockAlign: block,
                wBitsPerSample: pcm.width * 8,
                cbSize: 0,
            };
            let stream: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
            stream.SetBaseStream(&input, &SPDFID_WAVE_FORMAT_EX, &format)?;
            recognizer.SetInput(&stream, true)?;
            let context = recognizer.CreateRecoContext()?;
            context.SetNotifyWin32Event()?;
            let interest = (1u64 << SPEI_RECOGNITION.0)
                | (1u64 << SPEI_END_SR_STREAM.0)
                | (1u64 << SPEI_RESERVED1.0)
                | (1u64 << SPEI_RESERVED2.0);
            context.SetInterest(interest, interest)?;
            let grammar = context.CreateGrammar(1)?;
            grammar.LoadDictation(PCWSTR::null(), SPLO_STATIC)?;
            grammar.SetDictationState(SPRS_ACTIVE)?;
            recognizer.SetRecoState(SPRST_ACTIVE_ALWAYS)?;

            let timeout = Duration::from_millis((pcm.duration_ms() + 3_000).clamp(3_000, 30_000));
            let started = Instant::now();
            let mut segments = Vec::new();
            loop {
                let mut event = SPEVENT::default();
                let mut count = 0;
                context.GetEvents(1, &mut event, &mut count)?;
                if count == 0 {
                    let remaining = timeout.saturating_sub(started.elapsed()).as_millis() as u32;
                    if remaining == 0
                        || WaitForSingleObject(context.GetNotifyEventHandle().0, remaining)
                            != WAIT_OBJECT_0
                    {
                        return Err("Windows dictation timed out".into());
                    }
                    continue;
                }
                let code = event._bitfield & 0xffff;
                if code == SPEI_END_SR_STREAM.0 {
                    windows::core::HRESULT(event.lParam.0 as i32).ok()?;
                    return Ok(segments.join(" "));
                }
                if code == SPEI_RECOGNITION.0 && event.lParam.0 != 0 {
                    // SAPI transfers a reference to the recognition result with this event.
                    let phrase = ISpRecoResult::from_raw(event.lParam.0 as *mut _);
                    let mut text = PWSTR::null();
                    let all = SPPR_ALL_ELEMENTS.0 as u32;
                    phrase.GetText(all, all, true, &mut text, None)?;
                    if !text.is_null() {
                        segments.push(take_speech_string(text)?);
                    }
                }
            }
        })
    }

    unsafe fn recognizer_token(preferred: u16) -> AppResult<ISpObjectToken> {
        const PRIMARY_LANGUAGE: u16 = 0x03ff;
        let category: ISpObjectTokenCategory =
            CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
        category.SetId(SPCAT_RECOGNIZERS, false)?;
        let tokens = category.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
        let mut count = 0;
        tokens.GetCount(&mut count)?;
        let mut regional_match = None;
        for index in 0..count {
            let token = tokens.Item(index)?;
            let Some(languages) = token
                .OpenKey(w!("Attributes"))
                .and_then(|key| key.GetStringValue(w!("Language")))
                .ok()
                .filter(|ptr| !ptr.is_null())
            else {
                continue;
            };
            let languages = take_speech_string(languages)?;
            let ids = languages
                .split(';')
                .filter_map(|id| u16::from_str_radix(id.trim(), 16).ok());
            for id in ids {
                if id == preferred {
                    return Ok(token);
                }
                if regional_match.is_none() && id & PRIMARY_LANGUAGE == preferred & PRIMARY_LANGUAGE
                {
                    regional_match = Some(token.clone());
                }
            }
        }
        regional_match
            .ok_or("No Windows dictation recognizer is installed for this language".into())
    }

    unsafe fn take_speech_string(value: PWSTR) -> Result<String, std::string::FromUtf16Error> {
        let string = value.to_string();
        CoTaskMemFree(Some(value.0.cast()));
        string
    }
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
