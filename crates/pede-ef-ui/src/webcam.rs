use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebcamDevice {
    pub index: usize,
    pub name: String,
    pub symbolic_link: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WebcamResolutionPreset {
    Hd720,
    #[default]
    FullHd1080,
    MaxNative,
}

impl WebcamResolutionPreset {
    pub fn label(self) -> &'static str {
        match self {
            WebcamResolutionPreset::Hd720 => "720p (Fast)",
            WebcamResolutionPreset::FullHd1080 => "1080p (Crisp)",
            WebcamResolutionPreset::MaxNative => "Max Native",
        }
    }

    pub fn target_size(self) -> (u32, u32) {
        match self {
            WebcamResolutionPreset::Hd720 => (1280, 720),
            WebcamResolutionPreset::FullHd1080 => (1920, 1080),
            WebcamResolutionPreset::MaxNative => (3840, 2160),
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            WebcamResolutionPreset::Hd720,
            WebcamResolutionPreset::FullHd1080,
            WebcamResolutionPreset::MaxNative,
        ]
    }
}

#[derive(Clone)]
pub struct WebcamFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub seq: u64,
}

struct SharedWebcamState {
    latest: Mutex<Option<WebcamFrame>>,
    error: Mutex<Option<String>>,
    actual_size: Mutex<Option<(u32, u32)>>,
}

pub struct WebcamSession {
    pub device_index: usize,
    pub preset: WebcamResolutionPreset,
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    shared: Arc<SharedWebcamState>,
    worker: Option<JoinHandle<()>>,
}

impl WebcamSession {
    pub fn start(
        device_index: usize,
        preset: WebcamResolutionPreset,
        repaint_ctx: egui::Context,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(true));
        let shared = Arc::new(SharedWebcamState {
            latest: Mutex::new(None),
            error: Mutex::new(None),
            actual_size: Mutex::new(None),
        });

        let stop_t = Arc::clone(&stop);
        let running_t = Arc::clone(&running);
        let shared_t = Arc::clone(&shared);

        let worker = std::thread::Builder::new()
            .name(format!("pede-ef-webcam-{device_index}"))
            .spawn(move || {
                #[cfg(windows)]
                {
                    if let Err(err) =
                        win_mf::run_capture_loop(device_index, preset, &stop_t, &shared_t, &repaint_ctx)
                    {
                        if let Ok(mut e) = shared_t.error.lock() {
                            *e = Some(err);
                        }
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = (device_index, preset, &stop_t, &repaint_ctx);
                    if let Ok(mut e) = shared_t.error.lock() {
                        *e = Some(
                            "Native webcam capture is only enabled on Windows. Use Import Photo to scan files."
                                .into(),
                        );
                    }
                }
                running_t.store(false, Ordering::Release);
                repaint_ctx.request_repaint();
            })
            .map_err(|e| format!("Failed to spawn webcam thread: {e}"))?;

        Ok(Self {
            device_index,
            preset,
            stop,
            running,
            shared,
            worker: Some(worker),
        })
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    pub fn last_error(&self) -> Option<String> {
        self.shared.error.lock().ok().and_then(|g| g.clone())
    }

    pub fn actual_resolution(&self) -> Option<(u32, u32)> {
        self.shared.actual_size.lock().ok().and_then(|g| *g)
    }

    /// Returns a cloned frame only if its sequence number is newer than `last_seq`.
    pub fn take_if_newer(&self, last_seq: &mut u64) -> Option<WebcamFrame> {
        let guard = self.shared.latest.lock().ok()?;
        let frame = guard.as_ref()?;
        if frame.seq > *last_seq {
            *last_seq = frame.seq;
            Some(frame.clone())
        } else {
            None
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.running.store(false, Ordering::Release);
    }
}

impl Drop for WebcamSession {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn list_webcams() -> Result<Vec<WebcamDevice>, String> {
    #[cfg(windows)]
    {
        win_mf::list_devices()
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

#[cfg(windows)]
mod win_mf {
    use super::{SharedWebcamState, WebcamDevice, WebcamFrame, WebcamResolutionPreset};
    use eframe::egui;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use windows::core::{Interface, PWSTR};
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::Media::MediaFoundation::{
        IMFActivate, IMFAttributes, IMFMediaSource, IMFMediaType, IMFSourceReader,
        MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromMediaSource,
        MFEnumDeviceSources, MFShutdown, MFStartup, MFVideoFormat_RGB32,
        MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_MT_DEFAULT_STRIDE,
        MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
        MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
        MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFMediaType_Video, MFSTARTUP_NOSOCKET,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
    };

    struct ComMfGuard {
        uninit_com: bool,
        shutdown_mf: bool,
    }

    impl ComMfGuard {
        fn init() -> Result<Self, String> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let uninit_com = if hr == RPC_E_CHANGED_MODE {
                false
            } else if hr.is_err() {
                return Err(format!("CoInitializeEx failed: 0x{:08X}", hr.0 as u32));
            } else {
                true
            };

            if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) } {
                if uninit_com {
                    unsafe { CoUninitialize() };
                }
                return Err(format!("MFStartup failed: {e}"));
            }

            Ok(Self {
                uninit_com,
                shutdown_mf: true,
            })
        }
    }

    impl Drop for ComMfGuard {
        fn drop(&mut self) {
            if self.shutdown_mf {
                let _ = unsafe { MFShutdown() };
            }
            if self.uninit_com {
                unsafe { CoUninitialize() };
            }
        }
    }

    fn read_attr_string(attrs: &IMFAttributes, key: &windows::core::GUID) -> Option<String> {
        unsafe {
            let mut ptr = PWSTR::null();
            let mut len = 0u32;
            if attrs.GetAllocatedString(key, &mut ptr, &mut len).is_ok() && !ptr.is_null() {
                let slice = std::slice::from_raw_parts(ptr.0, len as usize);
                let s = String::from_utf16_lossy(slice);
                CoTaskMemFree(Some(ptr.0.cast()));
                Some(s)
            } else {
                None
            }
        }
    }

    fn enum_activates() -> Result<Vec<IMFActivate>, String> {
        unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 1)
                .map_err(|e| format!("MFCreateAttributes failed: {e}"))?;
            let attrs = attrs.ok_or_else(|| "MFCreateAttributes returned null".to_string())?;
            attrs
                .SetGUID(
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
                )
                .map_err(|e| format!("SetGUID VIDCAP failed: {e}"))?;

            let mut raw_ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
            let mut count = 0u32;
            MFEnumDeviceSources(&attrs, &mut raw_ptr, &mut count)
                .map_err(|e| format!("MFEnumDeviceSources failed: {e}"))?;

            let mut out = Vec::with_capacity(count as usize);
            if !raw_ptr.is_null() && count > 0 {
                let slice = std::slice::from_raw_parts(raw_ptr, count as usize);
                for item in slice {
                    if let Some(act) = item {
                        out.push(act.clone());
                    }
                }
                CoTaskMemFree(Some(raw_ptr.cast()));
            }
            Ok(out)
        }
    }

    pub fn list_devices() -> Result<Vec<WebcamDevice>, String> {
        let _guard = ComMfGuard::init()?;
        let activates = enum_activates()?;
        let mut devices = Vec::with_capacity(activates.len());
        for (idx, act) in activates.iter().enumerate() {
            let attrs: IMFAttributes = act
                .cast()
                .map_err(|e| format!("Cast IMFActivate to IMFAttributes failed: {e}"))?;
            let name = read_attr_string(&attrs, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                .unwrap_or_else(|| format!("Camera #{}", idx + 1));
            let symbolic_link =
                read_attr_string(&attrs, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
                    .unwrap_or_default();
            devices.push(WebcamDevice {
                index: idx,
                name,
                symbolic_link,
            });
        }
        Ok(devices)
    }

    fn pick_best_native_type(
        reader: &IMFSourceReader,
        target_w: u32,
        target_h: u32,
        prefer_max: bool,
    ) -> Option<(IMFMediaType, u64)> {
        let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let mut best: Option<(i64, IMFMediaType, u64)> = None;
        let target_px = (target_w as i64) * (target_h as i64);

        for idx in 0..128u32 {
            let Ok(mt) = (unsafe { reader.GetNativeMediaType(stream_idx, idx) }) else {
                break;
            };
            let Ok(packed) = (unsafe { mt.GetUINT64(&MF_MT_FRAME_SIZE) }) else {
                continue;
            };
            let w = (packed >> 32) as u32;
            let h = (packed & 0xFFFF_FFFF) as u32;
            if w == 0 || h == 0 {
                continue;
            }
            let fps = unsafe { mt.GetUINT64(&MF_MT_FRAME_RATE) }
                .ok()
                .map(|r| {
                    let num = (r >> 32) as i64;
                    let den = (r & 0xFFFF_FFFF).max(1) as i64;
                    num / den
                })
                .unwrap_or(15);
            let px = (w as i64) * (h as i64);
            let fps_bonus = if fps >= 24 {
                50_000
            } else if fps >= 15 {
                20_000
            } else {
                -400_000
            };
            let score = if prefer_max {
                px * 10 + fps_bonus
            } else {
                let diff = (px - target_px).abs();
                let penalty = if px > target_px * 2 { 10_000_000 } else { 0 };
                (i64::MAX / 4) - diff * 10 - penalty + fps_bonus
            };
            if best.as_ref().is_none_or(|(b, _, _)| score > *b) {
                best = Some((score, mt, packed));
            }
        }

        best.map(|(_, mt, packed)| (mt, packed))
    }

    pub fn run_capture_loop(
        device_index: usize,
        preset: WebcamResolutionPreset,
        stop: &AtomicBool,
        shared: &SharedWebcamState,
        repaint_ctx: &egui::Context,
    ) -> Result<(), String> {
        let _guard = ComMfGuard::init()?;
        let activates = enum_activates()?;
        let act = activates
            .get(device_index)
            .ok_or_else(|| format!("Webcam index {device_index} not found"))?;

        let media_source: IMFMediaSource = unsafe {
            act.ActivateObject()
                .map_err(|e| format!("Failed to activate camera: {e}"))?
        };

        let result = run_reader_loop(&media_source, preset, stop, shared, repaint_ctx);
        unsafe {
            let _ = media_source.Shutdown();
        }
        result
    }

    fn run_reader_loop(
        media_source: &IMFMediaSource,
        preset: WebcamResolutionPreset,
        stop: &AtomicBool,
        shared: &SharedWebcamState,
        repaint_ctx: &egui::Context,
    ) -> Result<(), String> {
        let stream_idx = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let reader: IMFSourceReader = unsafe {
            let mut attrs: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs, 2)
                .map_err(|e| format!("MFCreateAttributes failed: {e}"))?;
            let attrs = attrs.ok_or_else(|| "MFCreateAttributes returned null".to_string())?;
            let _ = attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1);
            let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
            MFCreateSourceReaderFromMediaSource(media_source, &attrs)
                .map_err(|e| format!("MFCreateSourceReaderFromMediaSource failed: {e}"))?
        };

        let (target_w, target_h) = preset.target_size();
        let chosen = pick_best_native_type(
            &reader,
            target_w,
            target_h,
            preset == WebcamResolutionPreset::MaxNative,
        );
        let chosen_packed_size = chosen.as_ref().map(|(_, p)| *p);
        if let Some((native_mt, _)) = chosen {
            unsafe {
                let _ = reader.SetCurrentMediaType(stream_idx, None, &native_mt);
            }
        }

        unsafe {
            let out_mt = MFCreateMediaType()
                .map_err(|e| format!("MFCreateMediaType failed: {e}"))?;
            out_mt
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("SetGUID MajorType failed: {e}"))?;
            out_mt
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|e| format!("SetGUID SubType RGB32 failed: {e}"))?;
            if let Some(packed) = chosen_packed_size {
                let _ = out_mt.SetUINT64(&MF_MT_FRAME_SIZE, packed);
            }
            if reader.SetCurrentMediaType(stream_idx, None, &out_mt).is_err() {
                let fallback_mt = MFCreateMediaType()
                    .map_err(|e| format!("MFCreateMediaType failed: {e}"))?;
                fallback_mt
                    .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                    .map_err(|e| format!("SetGUID MajorType failed: {e}"))?;
                fallback_mt
                    .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                    .map_err(|e| format!("SetGUID SubType RGB32 failed: {e}"))?;
                reader
                    .SetCurrentMediaType(stream_idx, None, &fallback_mt)
                    .map_err(|e| format!("SetCurrentMediaType RGB32 failed: {e}"))?;
            }
        }

        let current_mt = unsafe {
            reader
                .GetCurrentMediaType(stream_idx)
                .map_err(|e| format!("GetCurrentMediaType failed: {e}"))?
        };
        let packed_size = unsafe {
            current_mt
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map_err(|e| format!("GetUINT64 FrameSize failed: {e}"))?
        };
        let width = ((packed_size >> 32) as u32).max(1);
        let height = ((packed_size & 0xFFFF_FFFF) as u32).max(1);
        let default_stride = unsafe {
            current_mt
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|v| v as i32)
                .unwrap_or((width * 4) as i32)
        };

        if let Ok(mut sz) = shared.actual_size.lock() {
            *sz = Some((width, height));
        }

        let mut seq = 0u64;
        let mut scratch_rgba = vec![255u8; (width as usize) * (height as usize) * 4];

        while !stop.load(Ordering::Acquire) {
            let mut actual_stream = 0u32;
            let mut flags = 0u32;
            let mut timestamp = 0i64;
            let mut sample = None;

            let hr = unsafe {
                reader.ReadSample(
                    stream_idx,
                    0,
                    Some(&mut actual_stream),
                    Some(&mut flags),
                    Some(&mut timestamp),
                    Some(&mut sample),
                )
            };
            if let Err(e) = hr {
                return Err(format!("Webcam ReadSample failed: {e}"));
            }

            let Some(sample) = sample else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };

            let Ok(buf) = (unsafe { sample.ConvertToContiguousBuffer() }) else {
                continue;
            };

            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut max_len = 0u32;
            let mut cur_len = 0u32;
            if unsafe { buf.Lock(&mut data_ptr, Some(&mut max_len), Some(&mut cur_len)) }.is_err() {
                continue;
            }

            let row_bytes = (width as usize) * 4;
            let abs_stride = default_stride.unsigned_abs() as usize;
            let min_needed = abs_stride.saturating_mul(height as usize);
            let copied = if !data_ptr.is_null() && abs_stride >= row_bytes && (cur_len as usize) >= min_needed {
                let src_slice = unsafe { std::slice::from_raw_parts(data_ptr, cur_len as usize) };
                let bottom_up = default_stride < 0;
                for y in 0..(height as usize) {
                    let src_y = if bottom_up {
                        (height as usize - 1) - y
                    } else {
                        y
                    };
                    let src_row = &src_slice[src_y * abs_stride..src_y * abs_stride + row_bytes];
                    let dst_row = &mut scratch_rgba[y * row_bytes..(y + 1) * row_bytes];
                    for (spx, dpx) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                        // MF RGB32 is little-endian BGRX
                        dpx[0] = spx[2];
                        dpx[1] = spx[1];
                        dpx[2] = spx[0];
                        dpx[3] = 255;
                    }
                }
                true
            } else {
                false
            };

            unsafe {
                let _ = buf.Unlock();
            }

            if copied {
                seq += 1;
                let frame = WebcamFrame {
                    width,
                    height,
                    rgba: scratch_rgba.clone(),
                    seq,
                };
                if let Ok(mut guard) = shared.latest.lock() {
                    *guard = Some(frame);
                }
                repaint_ctx.request_repaint();
            }
        }

        Ok(())
    }
}
