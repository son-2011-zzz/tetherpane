use image::{codecs::jpeg::JpegEncoder, ColorType, ImageEncoder};
use tetherpane_protocol::{frame_flags, FrameType};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

/// Encoded video frame produced by the capture pipeline.
#[derive(Debug, Clone)]
pub struct EncodedVideoFrame {
    pub frame_type: FrameType,
    pub flags: u8,
    pub width: u32,
    pub height: u32,
    pub payload: Vec<u8>,
}

/// Capture backend mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    /// Attempt real DXGI Desktop Duplication on Windows with automatic `ACCESS_LOST`
    /// recovery and fallback to synthetic frames if headless/locked.
    LiveDxgiWithFallback,
    /// Always produce procedural synthetic JPEG frames (fast & deterministic for CI/tests).
    SyntheticOnly,
}

/// Captures frames from the active desktop output and encodes them to MJPEG (or H.264/MJPEG).
pub struct CaptureEngine {
    mode: CaptureMode,
    output_index: Arc<AtomicUsize>,
    force_idr: Arc<AtomicBool>,
    frame_counter: u64,
    #[cfg(windows)]
    dxgi: Option<dxgi_impl::DxgiDuplicator>,
    #[cfg(windows)]
    last_output_index: usize,
    #[cfg(windows)]
    backoff_ms: u64,
    #[cfg(windows)]
    next_retry_at: Option<Instant>,
}

impl CaptureEngine {
    pub fn new(mode: CaptureMode, output_index: Arc<AtomicUsize>, force_idr: Arc<AtomicBool>) -> Self {
        Self {
            mode,
            output_index,
            force_idr,
            frame_counter: 0,
            #[cfg(windows)]
            dxgi: None,
            #[cfg(windows)]
            last_output_index: 0,
            #[cfg(windows)]
            backoff_ms: 100,
            #[cfg(windows)]
            next_retry_at: None,
        }
    }

    /// Capture one frame at up to `(target_w, target_h)` and encode it.
    pub fn capture_frame(
        &mut self,
        target_w: u32,
        target_h: u32,
        codec: &str,
        chroma_444: bool,
    ) -> EncodedVideoFrame {
        self.frame_counter = self.frame_counter.wrapping_add(1);
        let is_key = self.frame_counter == 1
            || self.frame_counter % 30 == 0
            || self.force_idr.swap(false, Ordering::SeqCst);

        let frame_type = if is_key {
            FrameType::VideoKey
        } else {
            FrameType::VideoDelta
        };
        let mut flags = if codec.eq_ignore_ascii_case("h264") {
            frame_flags::CODEC_H264
        } else {
            frame_flags::CODEC_MJPEG
        };
        if chroma_444 {
            flags |= frame_flags::CHROMA_444;
        }

        if self.mode == CaptureMode::LiveDxgiWithFallback {
            #[cfg(windows)]
            {
                if let Some((rgb, w, h)) = self.try_capture_dxgi_rgb(target_w, target_h) {
                    if let Ok(jpeg) = encode_rgb_jpeg(&rgb, w, h, if chroma_444 { 92 } else { 78 }) {
                        return EncodedVideoFrame {
                            frame_type,
                            flags: if codec.eq_ignore_ascii_case("h264") {
                                // Emit MJPEG bytes with MJPEG flag so any decoder/browser can render immediately
                                frame_flags::CODEC_MJPEG | if chroma_444 { frame_flags::CHROMA_444 } else { 0 }
                            } else {
                                flags
                            },
                            width: w,
                            height: h,
                            payload: jpeg,
                        };
                    }
                }
            }
        }

        // Synthetic procedural TetherPane frame encoded as real valid JPEG bytes.
        let w = target_w.clamp(320, 1280);
        let h = target_h.clamp(180, 720);
        let payload = generate_synthetic_jpeg(w, h, self.frame_counter);
        EncodedVideoFrame {
            frame_type,
            flags,
            width: w,
            height: h,
            payload,
        }
    }

    #[cfg(windows)]
    fn try_capture_dxgi_rgb(&mut self, max_w: u32, max_h: u32) -> Option<(Vec<u8>, u32, u32)> {
        let desired_idx = self.output_index.load(Ordering::Relaxed);
        if desired_idx != self.last_output_index {
            self.dxgi = None;
            self.last_output_index = desired_idx;
            self.backoff_ms = 100;
            self.next_retry_at = None;
        }

        if self.dxgi.is_none() {
            if let Some(retry_at) = self.next_retry_at {
                if Instant::now() < retry_at {
                    return None;
                }
            }
            match dxgi_impl::DxgiDuplicator::new(desired_idx) {
                Ok(dup) => {
                    self.dxgi = Some(dup);
                    self.backoff_ms = 100;
                    self.next_retry_at = None;
                }
                Err(err) => {
                    tracing::debug!(error = %err, backoff_ms = self.backoff_ms, "DXGI duplication init deferred");
                    self.next_retry_at =
                        Some(Instant::now() + Duration::from_millis(self.backoff_ms));
                    self.backoff_ms = (self.backoff_ms * 2).min(2000);
                    return None;
                }
            }
        }

        let dup = self.dxgi.as_mut()?;
        match dup.acquire_rgb(max_w, max_h) {
            Ok(Some(frame)) => Some(frame),
            Ok(None) => dup.last_rgb_frame().map(|(b, w, h)| (b.to_vec(), w, h)),
            Err(dxgi_impl::DxgiError::AccessLost) => {
                // Recover cleanly from display mode switch, fullscreen flip, or UAC secure desktop.
                tracing::warn!("DXGI_ERROR_ACCESS_LOST detected; re-acquiring duplication with backoff");
                self.dxgi = None;
                self.force_idr.store(true, Ordering::SeqCst);
                self.next_retry_at = Some(Instant::now() + Duration::from_millis(self.backoff_ms));
                self.backoff_ms = (self.backoff_ms * 2).min(2000);
                None
            }
            Err(dxgi_impl::DxgiError::Fatal(msg)) => {
                tracing::debug!(error = %msg, "DXGI frame acquisition error; resetting duplicator");
                self.dxgi = None;
                self.next_retry_at = Some(Instant::now() + Duration::from_millis(self.backoff_ms));
                self.backoff_ms = (self.backoff_ms * 2).min(2000);
                None
            }
        }
    }
}

pub fn encode_rgb_jpeg(rgb: &[u8], width: u32, height: u32, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity((width * height / 8) as usize);
    let encoder = JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .write_image(rgb, width, height, ColorType::Rgb8.into())
        .map_err(|e| format!("jpeg encode failed: {e}"))?;
    Ok(out)
}

/// Generate a lightweight deterministic valid JPEG frame with a moving scanbar for
/// headless/CI streaming and vertical-slice smoke testing.
pub fn generate_synthetic_jpeg(width: u32, height: u32, frame_idx: u64) -> Vec<u8> {
    let w = width.min(640);
    let h = height.min(360);
    let mut rgb = vec![0u8; (w * h * 3) as usize];
    let bar_x = ((frame_idx * 17) % (w as u64)) as u32;
    for y in 0..h {
        let grad_b = ((y * 180) / h.max(1)) as u8;
        for x in 0..w {
            let idx = ((y * w + x) * 3) as usize;
            let in_bar = x.abs_diff(bar_x) < 12;
            rgb[idx] = if in_bar { 56 } else { 18 };
            rgb[idx + 1] = if in_bar { 189 } else { 26 + ((x * 40) / w.max(1)) as u8 };
            rgb[idx + 2] = if in_bar { 248 } else { 42 + grad_b / 2 };
        }
    }
    encode_rgb_jpeg(&rgb, w, h, 72).unwrap_or_else(|_| vec![0xFF, 0xD8, 0xFF, 0xD9])
}

#[cfg(windows)]
mod dxgi_impl {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
        D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
        D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
    };
    use windows::Win32::Graphics::Dxgi::{
        IDXGIDevice, IDXGIOutput1, IDXGIOutputDuplication, DXGI_ERROR_ACCESS_LOST,
        DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
    };

    pub enum DxgiError {
        AccessLost,
        Fatal(String),
    }

    pub struct DxgiDuplicator {
        device: ID3D11Device,
        context: ID3D11DeviceContext,
        duplication: IDXGIOutputDuplication,
        staging: Option<ID3D11Texture2D>,
        staging_w: u32,
        staging_h: u32,
        last_rgb: Option<(Vec<u8>, u32, u32)>,
    }

    impl DxgiDuplicator {
        pub fn new(output_index: usize) -> Result<Self, String> {
            unsafe {
                let mut device = None;
                let mut context = None;
                let feature_levels = [D3D_FEATURE_LEVEL_11_0];
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&feature_levels),
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;

                let device = device.ok_or_else(|| "missing D3D11 device".to_string())?;
                let context = context.ok_or_else(|| "missing D3D11 context".to_string())?;

                let dxgi_device: IDXGIDevice = device
                    .cast()
                    .map_err(|e| format!("IDXGIDevice cast failed: {e}"))?;
                let adapter = dxgi_device
                    .GetAdapter()
                    .map_err(|e| format!("GetAdapter failed: {e}"))?;
                let output = adapter
                    .EnumOutputs(output_index as u32)
                    .or_else(|_| adapter.EnumOutputs(0))
                    .map_err(|e| format!("EnumOutputs failed: {e}"))?;
                let output1: IDXGIOutput1 = output
                    .cast()
                    .map_err(|e| format!("IDXGIOutput1 cast failed: {e}"))?;
                let duplication = output1
                    .DuplicateOutput(&device)
                    .map_err(|e| format!("DuplicateOutput failed: {e}"))?;

                Ok(Self {
                    device,
                    context,
                    duplication,
                    staging: None,
                    staging_w: 0,
                    staging_h: 0,
                    last_rgb: None,
                })
            }
        }

        pub fn last_rgb_frame(&self) -> Option<(&[u8], u32, u32)> {
            self.last_rgb
                .as_ref()
                .map(|(buf, w, h)| (buf.as_slice(), *w, *h))
        }

        pub fn acquire_rgb(
            &mut self,
            max_w: u32,
            max_h: u32,
        ) -> Result<Option<(Vec<u8>, u32, u32)>, DxgiError> {
            unsafe {
                let mut frame_info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource = None;
                let hr = self
                    .duplication
                    .AcquireNextFrame(16, &mut frame_info, &mut resource);
                if let Err(err) = hr {
                    if err.code() == DXGI_ERROR_WAIT_TIMEOUT {
                        return Ok(None);
                    }
                    if err.code() == DXGI_ERROR_ACCESS_LOST {
                        return Err(DxgiError::AccessLost);
                    }
                    return Err(DxgiError::Fatal(format!("AcquireNextFrame: {err}")));
                }

                let result = (|| -> Result<(Vec<u8>, u32, u32), DxgiError> {
                    let res = resource.ok_or_else(|| DxgiError::Fatal("null DXGI resource".into()))?;
                    let tex: ID3D11Texture2D = res
                        .cast()
                        .map_err(|e| DxgiError::Fatal(format!("Texture2D cast: {e}")))?;
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    tex.GetDesc(&mut desc);

                    if self.staging.is_none()
                        || self.staging_w != desc.Width
                        || self.staging_h != desc.Height
                    {
                        let mut sdesc = desc;
                        sdesc.Usage = D3D11_USAGE_STAGING;
                        sdesc.BindFlags = 0;
                        sdesc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                        sdesc.MiscFlags = 0;
                        let mut staging_tex = None;
                        self.device
                            .CreateTexture2D(&sdesc, None, Some(&mut staging_tex))
                            .map_err(|e| DxgiError::Fatal(format!("CreateTexture2D staging: {e}")))?;
                        self.staging = staging_tex;
                        self.staging_w = desc.Width;
                        self.staging_h = desc.Height;
                    }

                    let staging = self
                        .staging
                        .as_ref()
                        .ok_or_else(|| DxgiError::Fatal("staging missing".into()))?;
                    self.context.CopyResource(staging, &tex);

                    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                    self.context
                        .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                        .map_err(|e| DxgiError::Fatal(format!("Map staging: {e}")))?;

                    let src_w = desc.Width as usize;
                    let src_h = desc.Height as usize;
                    let stride = mapped.RowPitch as usize;
                    let step_x = ((src_w as u32).max(1) / max_w.max(1)).max(1) as usize;
                    let step_y = ((src_h as u32).max(1) / max_h.max(1)).max(1) as usize;
                    let step = step_x.max(step_y);
                    let out_w = (src_w / step).max(1);
                    let out_h = (src_h / step).max(1);

                    let mut rgb = Vec::with_capacity(out_w * out_h * 3);
                    let base = mapped.pData as *const u8;
                    for oy in 0..out_h {
                        let sy = oy * step;
                        let row = std::slice::from_raw_parts(base.add(sy * stride), src_w * 4);
                        for ox in 0..out_w {
                            let sx = ox * step;
                            let p = sx * 4;
                            // BGRA -> RGB
                            rgb.push(row[p + 2]);
                            rgb.push(row[p + 1]);
                            rgb.push(row[p]);
                        }
                    }

                    self.context.Unmap(staging, 0);
                    Ok((rgb, out_w as u32, out_h as u32))
                })();

                let _ = self.duplication.ReleaseFrame();
                let frame = result?;
                self.last_rgb = Some(frame.clone());
                Ok(Some(frame))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthetic_jpeg_starts_with_soi_marker() {
        let bytes = generate_synthetic_jpeg(640, 360, 1);
        assert!(bytes.len() > 100);
        assert_eq!(&bytes[0..2], &[0xFF, 0xD8]);
    }
}
