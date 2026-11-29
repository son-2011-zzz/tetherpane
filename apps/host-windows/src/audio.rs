use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tokio::sync::mpsc;

/// Captured 48kHz 16-bit stereo PCM audio chunk ready to frame as `FrameType::Audio`.
#[derive(Debug, Clone)]
pub struct AudioChunk {
    pub sample_rate: u32,
    pub channels: u16,
    pub pcm_i16_le: Vec<u8>,
}

/// Start WASAPI loopback audio capture on Windows (falling back cleanly to silent
/// 20ms PCM frames when running in synthetic/headless mode or when no render device exists).
pub fn spawn_audio_capture(
    synthetic_only: bool,
    stop: Arc<AtomicBool>,
) -> mpsc::Receiver<AudioChunk> {
    let (tx, rx) = mpsc::channel(32);

    std::thread::Builder::new()
        .name("tetherpane-wasapi-loopback".into())
        .spawn(move || {
            if !synthetic_only {
                #[cfg(windows)]
                {
                    if let Err(err) = run_wasapi_loopback(&tx, &stop) {
                        tracing::debug!(
                            error = %err,
                            "WASAPI loopback unavailable; switching to silent PCM fallback"
                        );
                    } else {
                        return;
                    }
                }
            }

            // Synthetic 20ms 48kHz stereo 16-bit PCM frame (960 frames * 2 ch * 2 bytes = 3840 bytes)
            let chunk_bytes = vec![0u8; 3840];
            while !stop.load(Ordering::Relaxed) {
                let chunk = AudioChunk {
                    sample_rate: 48_000,
                    channels: 2,
                    pcm_i16_le: chunk_bytes.clone(),
                };
                if tx.blocking_send(chunk).is_err() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        })
        .expect("spawn audio thread");

    rx
}

#[cfg(windows)]
fn run_wasapi_loopback(
    tx: &mpsc::Sender<AudioChunk>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        struct ComGuard;
        impl Drop for ComGuard {
            fn drop(&mut self) {
                unsafe { CoUninitialize() };
            }
        }
        let _com = ComGuard;

        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let audio_client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate IAudioClient failed: {e}"))?;

        let mix_format_ptr = audio_client
            .GetMixFormat()
            .map_err(|e| format!("GetMixFormat failed: {e}"))?;
        let mix_format = *mix_format_ptr;
        let sample_rate = mix_format.nSamplesPerSec;
        let channels = mix_format.nChannels;
        let block_align = mix_format.nBlockAlign as usize;

        // 40ms buffer duration in 100ns units
        let hns_buffer_duration = 400_000i64;
        let init_res = audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            hns_buffer_duration,
            0,
            mix_format_ptr,
            None,
        );
        CoTaskMemFree(Some(mix_format_ptr as *const _));
        init_res.map_err(|e| format!("IAudioClient::Initialize loopback failed: {e}"))?;

        let capture_client: IAudioCaptureClient = audio_client
            .GetService()
            .map_err(|e| format!("GetService IAudioCaptureClient failed: {e}"))?;

        audio_client
            .Start()
            .map_err(|e| format!("IAudioClient::Start failed: {e}"))?;

        while !stop.load(Ordering::Relaxed) {
            let mut packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            while packet_len > 0 && !stop.load(Ordering::Relaxed) {
                let mut data_ptr = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                if capture_client
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .is_ok()
                {
                    let byte_len = (num_frames as usize).saturating_mul(block_align);
                    let pcm = if byte_len > 0 && !data_ptr.is_null() {
                        std::slice::from_raw_parts(data_ptr, byte_len).to_vec()
                    } else {
                        vec![0u8; byte_len]
                    };
                    let _ = capture_client.ReleaseBuffer(num_frames);

                    if !pcm.is_empty()
                        && tx
                            .blocking_send(AudioChunk {
                                sample_rate,
                                channels,
                                pcm_i16_le: pcm,
                            })
                            .is_err()
                    {
                        let _ = audio_client.Stop();
                        return Ok(());
                    }
                } else {
                    break;
                }
                packet_len = capture_client.GetNextPacketSize().unwrap_or(0);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let _ = audio_client.Stop();
        Ok(())
    }
}
