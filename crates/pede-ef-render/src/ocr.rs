use crate::{pick_builtin_pdfium_font, CachedFrame, HybridRenderer, RenderError, PDFIUM_INSTANCE};
use image::{DynamicImage, ImageEncoder, RgbaImage};
use pede_ef_core::ops::page_media_box;
use pede_ef_core::ops::text::{add_text_box, TextAlign, TextBoxSpec};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum OcrMode {
    #[default]
    ApproximateFont,
    GenerateVectorFont,
    CroppedGlyphAtlas,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrOptions {
    pub language: Option<String>,
    pub dpi: u32,
    pub replace_background: bool,
    pub crop_rect_pt: Option<[f64; 4]>,
    #[serde(default)]
    pub mode: OcrMode,
    #[serde(default = "default_true")]
    pub mimic_scan_appearance: bool,
    #[serde(default)]
    pub generate_vector_font: bool,
    #[serde(default)]
    pub preferred_font_family: Option<String>,
    #[serde(default)]
    pub system_font_candidates: Vec<String>,
    #[serde(skip)]
    pub custom_font_ttf: Option<Vec<u8>>,
}

fn default_true() -> bool {
    true
}

impl Default for OcrOptions {
    fn default() -> Self {
        Self {
            language: None,
            dpi: 240,
            replace_background: true,
            crop_rect_pt: None,
            mode: OcrMode::ApproximateFont,
            mimic_scan_appearance: true,
            generate_vector_font: false,
            preferred_font_family: None,
            system_font_candidates: Vec::new(),
            custom_font_ttf: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrAtlasFieldMeta {
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub text: String,
    pub font_size_pt: f32,
    pub text_image_obj_idx: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxOcrWord {
    pub text: String,
    pub line_index: usize,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxOcrResult {
    pub page_index: usize,
    pub box_rect_pt: [f64; 4],
    pub words: Vec<BoxOcrWord>,
    pub full_text: String,
    pub language_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrWordBox {
    pub text: String,
    pub x_px: f64,
    pub y_px: f64,
    pub w_px: f64,
    pub h_px: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawOcrLine {
    pub words: Vec<OcrWordBox>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrTextBlock {
    pub text: String,
    pub x_pt: f64,
    pub y_pt: f64,
    pub width_pt: f64,
    pub height_pt: f64,
    pub font_name: String,
    pub font_size_pt: f32,
    pub text_rgb: [u8; 3],
    pub bg_rgb: [u8; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrPageReport {
    pub page_index: usize,
    pub blocks: Vec<OcrTextBlock>,
    pub full_text: String,
    pub language_used: String,
    #[serde(default)]
    pub suggested_fonts: Vec<String>,
    #[serde(skip)]
    pub generated_font_ttf: Option<Vec<u8>>,
    #[serde(default)]
    pub generated_font_chars: Vec<char>,
    #[serde(skip)]
    pub generated_atlas: Option<crate::glyph_atlas::ScannedGlyphAtlas>,
    #[serde(default)]
    pub atlas_fields: Vec<OcrAtlasFieldMeta>,
}

/// Suggest nearest similar installed system fonts + standard PDF fonts matching the scanned style.
pub fn suggest_similar_fonts(
    is_serif: bool,
    is_mono: bool,
    is_bold: bool,
    system_families: &[String],
    hint_fonts: &[String],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let preferred_lists: &[&str] = if is_mono {
        &[
            "Consolas",
            "Courier New",
            "Cascadia Mono",
            "Lucida Console",
            "DejaVu Sans Mono",
            "Courier",
        ]
    } else if is_serif {
        &[
            "Times New Roman",
            "Georgia",
            "Cambria",
            "Garamond",
            "Palatino Linotype",
            "Book Antiqua",
            "Times-Roman",
        ]
    } else {
        &[
            "Arial",
            "Calibri",
            "Segoe UI",
            "Verdana",
            "Tahoma",
            "Trebuchet MS",
            "Helvetica",
        ]
    };

    for hint in hint_fonts {
        let h_low = hint.to_ascii_lowercase();
        if let Some(found) = system_families
            .iter()
            .find(|sf| sf.to_ascii_lowercase().contains(&h_low) || h_low.contains(&sf.to_ascii_lowercase()))
        {
            if !out.contains(found) {
                out.push(found.clone());
            }
        }
    }
    for &cand in preferred_lists {
        if let Some(found) = system_families
            .iter()
            .find(|sf| sf.eq_ignore_ascii_case(cand))
        {
            if !out.contains(found) {
                out.push(found.clone());
            }
        }
    }
    let builtin = if is_mono {
        if is_bold { "Courier-Bold" } else { "Courier" }
    } else if is_serif {
        if is_bold { "Times-Bold" } else { "Times-Roman" }
    } else if is_bold {
        "Helvetica-Bold"
    } else {
        "Helvetica"
    };
    if !out.iter().any(|f| f.eq_ignore_ascii_case(builtin)) {
        out.push(builtin.to_string());
    }
    out.truncate(6);
    out
}

#[derive(Deserialize)]
struct PsOcrOutput {
    lang: Option<String>,
    lines: Vec<PsOcrLine>,
}

#[derive(Deserialize)]
struct PsOcrLine {
    words: Vec<PsOcrWord>,
}

#[derive(Deserialize)]
struct PsOcrWord {
    t: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn available_ocr_languages() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let ps = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; \
            Add-Type -AssemblyName System.Runtime.WindowsRuntime; \
            $null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]; \
            [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | ForEach-Object { $_.LanguageTag }";
        if let Ok(out) = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", ps])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout);
                let langs: Vec<String> = s
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                if !langs.is_empty() {
                    return langs;
                }
            }
        }
    }
    vec!["en-US".to_string()]
}

pub fn run_winrt_ocr_on_png(
    png_bytes: &[u8],
    lang: Option<&str>,
) -> Result<(String, Vec<RawOcrLine>), RenderError> {
    #[cfg(not(windows))]
    {
        let _ = (png_bytes, lang);
        return Err(RenderError::Render(
            "Built-in WinRT OCR is only available on Windows".into(),
        ));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp_path = std::env::temp_dir().join(format!("pede_ef_ocr_{ts}.png"));
        std::fs::write(&tmp_path, png_bytes)
            .map_err(|e| RenderError::Render(format!("Failed staging OCR bitmap: {e}")))?;
        let _guard = TempFileGuard(tmp_path.clone());

        let escaped_path = tmp_path.to_string_lossy().replace('\'', "''");
        let lang_arg = lang
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.eq_ignore_ascii_case("auto"))
            .map(|l| format!("'{}'", l.replace('\'', "''")))
            .unwrap_or_else(|| "''".into());

        let script = format!(
            r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
[System.Threading.Thread]::CurrentThread.CurrentCulture = [System.Globalization.CultureInfo]::InvariantCulture
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Globalization.Language, Windows.Foundation, ContentType = WindowsRuntime]
$asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }}
function Await-Rt($op, [Type]$t) {{
    $m = ($asTask | Where-Object {{ $_.IsGenericMethod }})[0].MakeGenericMethod($t)
    $task = $m.Invoke($null, @($op))
    $task.Wait()
    return $task.Result
}}
$langTag = {lang_arg}
$eng = $null
if ($langTag -ne '') {{
    $langObj = New-Object Windows.Globalization.Language($langTag)
    $eng = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($langObj)
}}
if ($null -eq $eng) {{
    $eng = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
}}
if ($null -eq $eng) {{
    $avail = [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages
    foreach ($a in $avail) {{ $eng = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($a); if ($eng) {{ break }} }}
}}
if ($null -eq $eng) {{ throw 'No Windows OCR recognizer language installed.' }}
$file = Await-Rt ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{escaped_path}')) ([Windows.Storage.StorageFile])
$stream = Await-Rt ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$dec = Await-Rt ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bmp = Await-Rt ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$res = Await-Rt ($eng.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
$stream.Dispose()
$linesOut = New-Object System.Collections.ArrayList
foreach ($ln in $res.Lines) {{
    $wArr = New-Object System.Collections.ArrayList
    foreach ($wd in $ln.Words) {{
        $r = $wd.BoundingRect
        [void]$wArr.Add(@{{ t = $wd.Text; x = [double]$r.X; y = [double]$r.Y; w = [double]$r.Width; h = [double]$r.Height }})
    }}
    if ($wArr.Count -gt 0) {{
        [void]$linesOut.Add(@{{ words = $wArr }})
    }}
}}
@{{ lang = $eng.RecognizerLanguage.LanguageTag; lines = $linesOut }} | ConvertTo-Json -Depth 5 -Compress
"#
        );

        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| RenderError::Render(format!("Failed spawning WinRT OCR: {e}")))?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(RenderError::Render(format!("OCR failed: {}", err.trim())));
        }

        let raw_json = String::from_utf8_lossy(&out.stdout);
        let parsed: PsOcrOutput = serde_json::from_str(raw_json.trim()).map_err(|e| {
            RenderError::Render(format!("Failed parsing OCR output: {e} | raw={raw_json}"))
        })?;
        let lines = parsed
            .lines
            .into_iter()
            .map(|l| RawOcrLine {
                words: l
                    .words
                    .into_iter()
                    .map(|w| OcrWordBox {
                        text: w.t,
                        x_px: w.x,
                        y_px: w.y,
                        w_px: w.w,
                        h_px: w.h,
                    })
                    .collect(),
            })
            .collect();
        Ok((parsed.lang.unwrap_or_else(|| "en-US".into()), lines))
    }
}

fn sample_block_colors_and_metrics(
    frame: &CachedFrame,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    words: &[OcrWordBox],
) -> ([u8; 3], [u8; 3], f64, f64) {
    let fw = frame.width as i32;
    let fh = frame.height as i32;
    if fw <= 0 || fh <= 0 || frame.rgba.len() < (fw * fh * 4) as usize {
        return ([0, 0, 0], [255, 255, 255], 0.22, 0.0);
    }

    let rx0 = (x0.floor() as i32).clamp(0, fw - 1);
    let ry0 = (y0.floor() as i32).clamp(0, fh - 1);
    let rx1 = (x1.ceil() as i32).clamp(rx0 + 1, fw);
    let ry1 = (y1.ceil() as i32).clamp(ry0 + 1, fh);

    // Sample border perimeter around box for background paper color
    let bx0 = (rx0 - 3).clamp(0, fw - 1);
    let by0 = (ry0 - 3).clamp(0, fh - 1);
    let bx1 = (rx1 + 3).clamp(bx0 + 1, fw);
    let by1 = (ry1 + 3).clamp(by0 + 1, fh);

    let mut bg_samples: Vec<(u32, [u8; 3])> = Vec::new();
    for x in bx0..bx1 {
        for y in [by0, by1 - 1] {
            let idx = ((y * fw + x) * 4) as usize;
            let rgb = [frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]];
            let lum = rgb[0] as u32 * 299 + rgb[1] as u32 * 587 + rgb[2] as u32 * 114;
            bg_samples.push((lum, rgb));
        }
    }
    for y in by0..by1 {
        for x in [bx0, bx1 - 1] {
            let idx = ((y * fw + x) * 4) as usize;
            let rgb = [frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]];
            let lum = rgb[0] as u32 * 299 + rgb[1] as u32 * 587 + rgb[2] as u32 * 114;
            bg_samples.push((lum, rgb));
        }
    }
    bg_samples.sort_by_key(|s| s.0);
    let bg_rgb = if bg_samples.is_empty() {
        [255, 255, 255]
    } else {
        // Upper-quartile pixel minimizes neighboring strokes bleeding into border
        bg_samples[(bg_samples.len() * 3) / 4].1
    };
    let bg_lum = (bg_rgb[0] as f64 * 0.299 + bg_rgb[1] as f64 * 0.587 + bg_rgb[2] as f64 * 0.114) / 255.0;

    // Sample interior ink pixels vs background luminance
    let mut ink_count = 0usize;
    let mut total_count = 0usize;
    let mut band_ink = [0usize; 3]; // top 20%, middle 60%, bottom 20%
    let mut band_tot = [0usize; 3];
    let mut ink_pixels: Vec<(f64, [u8; 3])> = Vec::new();

    let h_box = (ry1 - ry0).max(1) as f64;
    for y in ry0..ry1 {
        let frac = (y - ry0) as f64 / h_box;
        let b_idx = if frac < 0.20 {
            0
        } else if frac > 0.80 {
            2
        } else {
            1
        };
        for x in rx0..rx1 {
            let idx = ((y * fw + x) * 4) as usize;
            let rgb = [frame.rgba[idx], frame.rgba[idx + 1], frame.rgba[idx + 2]];
            let lum = (rgb[0] as f64 * 0.299 + rgb[1] as f64 * 0.587 + rgb[2] as f64 * 0.114) / 255.0;
            total_count += 1;
            band_tot[b_idx] += 1;
            if (bg_lum - lum).abs() > 0.18 {
                ink_count += 1;
                band_ink[b_idx] += 1;
                ink_pixels.push(((bg_lum - lum).abs(), rgb));
            }
        }
    }

    let text_rgb = if ink_pixels.is_empty() {
        [0, 0, 0]
    } else {
        ink_pixels.sort_by(|a, b| b.0.total_cmp(&a.0));
        let top_n = (ink_pixels.len() / 3).max(1);
        let (mut sr, mut sg, mut sb) = (0u64, 0u64, 0u64);
        for (_, c) in &ink_pixels[..top_n] {
            sr += c[0] as u64;
            sg += c[1] as u64;
            sb += c[2] as u64;
        }
        [
            (sr / top_n as u64) as u8,
            (sg / top_n as u64) as u8,
            (sb / top_n as u64) as u8,
        ]
    };

    let ink_density = if total_count > 0 {
        ink_count as f64 / total_count as f64
    } else {
        0.22
    };

    // Serif vs Sans edge density ratio (top+bottom cap serif flare vs mid body)
    let mid_d = if band_tot[1] > 0 {
        band_ink[1] as f64 / band_tot[1] as f64
    } else {
        0.2
    };
    let end_d = ((band_ink[0] + band_ink[2]) as f64) / ((band_tot[0] + band_tot[2]).max(1) as f64);
    let serif_flare = if mid_d > 0.05 { end_d / mid_d } else { 1.0 };

    let _ = words;
    (text_rgb, bg_rgb, ink_density, serif_flare)
}

pub fn infer_ocr_font_name(
    words: &[OcrWordBox],
    ink_density: f64,
    serif_flare: f64,
    hint_fonts: &[String],
) -> String {
    let mut char_widths = Vec::new();
    for w in words {
        let len = w.text.chars().count();
        if len >= 2 && w.w_px > 4.0 {
            char_widths.push(w.w_px / len as f64);
        }
    }
    let hint_serif = hint_fonts.iter().any(|f| {
        let l = f.to_ascii_lowercase();
        l.contains("times") || l.contains("serif") || l.contains("georgia") || l.contains("cambria") || l.contains("garamond")
    });
    let hint_mono = hint_fonts.iter().any(|f| {
        let l = f.to_ascii_lowercase();
        l.contains("courier") || l.contains("mono") || l.contains("consolas")
    });
    let mut is_mono = false;
    if !hint_serif && char_widths.len() >= 3 {
        let mean = char_widths.iter().sum::<f64>() / char_widths.len() as f64;
        let var = char_widths
            .iter()
            .map(|c| (c - mean).powi(2))
            .sum::<f64>()
            / char_widths.len() as f64;
        if mean > 1.0 && (var.sqrt() / mean) < 0.06 {
            is_mono = true;
        }
    }
    let is_bold = ink_density > 0.34;
    let is_serif = hint_serif || serif_flare > 1.18;

    if is_mono || hint_mono {
        if is_bold { "Courier-Bold".into() } else { "Courier".into() }
    } else if is_serif {
        if is_bold { "Times-Bold".into() } else { "Times-Roman".into() }
    } else if is_bold {
        "Helvetica-Bold".into()
    } else {
        "Helvetica".into()
    }
}

/// Split raw OCR lines into cleanly positioned, column-separated editable text blocks
/// using matched font style, size, and sampled ink/background colors.
pub fn arrange_and_style_ocr_blocks(
    raw_lines: &[RawOcrLine],
    frame: &CachedFrame,
    page_w_pt: f64,
    page_h_pt: f64,
    crop_offset_pt: (f64, f64),
    hint_fonts: &[String],
) -> Vec<OcrTextBlock> {
    let fw = frame.width.max(1) as f64;
    let fh = frame.height.max(1) as f64;
    let pt_per_px_x = page_w_pt / fw;
    let pt_per_px_y = page_h_pt / fh;

    let mut groups: Vec<Vec<OcrWordBox>> = Vec::new();
    for line in raw_lines {
        if line.words.is_empty() {
            continue;
        }
        let mut sorted = line.words.clone();
        sorted.sort_by(|a, b| a.x_px.total_cmp(&b.x_px));
        let avg_h = sorted.iter().map(|w| w.h_px).sum::<f64>() / sorted.len() as f64;
        let gap_thresh = (avg_h * 2.2).max(24.0);

        let mut cur: Vec<OcrWordBox> = Vec::new();
        for w in sorted {
            if let Some(prev) = cur.last() {
                let gap = w.x_px - (prev.x_px + prev.w_px);
                if gap > gap_thresh {
                    groups.push(std::mem::take(&mut cur));
                }
            }
            cur.push(w);
        }
        if !cur.is_empty() {
            groups.push(cur);
        }
    }

    let mut blocks = Vec::with_capacity(groups.len());
    for words in groups {
        let text = words
            .iter()
            .map(|w| w.text.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if text.is_empty() {
            continue;
        }
        let x0_px = words.iter().map(|w| w.x_px).fold(f64::MAX, f64::min);
        let y0_px = words.iter().map(|w| w.y_px).fold(f64::MAX, f64::min);
        let x1_px = words.iter().map(|w| w.x_px + w.w_px).fold(0.0, f64::max);
        let y1_px = words.iter().map(|w| w.y_px + w.h_px).fold(0.0, f64::max);

        let w_px = (x1_px - x0_px).max(4.0);
        let h_px = (y1_px - y0_px).max(4.0);

        let x_pt = crop_offset_pt.0 + x0_px * pt_per_px_x;
        let w_pt = w_px * pt_per_px_x;
        let h_pt = h_px * pt_per_px_y;
        // Convert top-down pixel Y to bottom-up PDF Y
        let y_pt = crop_offset_pt.1 + (page_h_pt - y1_px * pt_per_px_y);

        let (text_rgb, bg_rgb, ink_density, serif_flare) =
            sample_block_colors_and_metrics(frame, x0_px, y0_px, x1_px, y1_px, &words);
        let font_name = infer_ocr_font_name(&words, ink_density, serif_flare, hint_fonts);

        let mut font_sz = (h_pt * 0.86).clamp(5.0, 96.0);
        let est_text_w = text.chars().count() as f64 * font_sz * 0.52;
        if est_text_w > w_pt * 1.18 && est_text_w > 1.0 {
            font_sz = (font_sz * ((w_pt * 1.12) / est_text_w)).clamp(4.5, 96.0);
        }

        blocks.push(OcrTextBlock {
            text,
            x_pt,
            y_pt,
            width_pt: w_pt,
            height_pt: h_pt,
            font_name,
            font_size_pt: font_sz as f32,
            text_rgb,
            bg_rgb,
        });
    }

    // Top-to-bottom, left-to-right reading order
    blocks.sort_by(|a, b| {
        if (a.y_pt - b.y_pt).abs() > 8.0 {
            b.y_pt.total_cmp(&a.y_pt)
        } else {
            a.x_pt.total_cmp(&b.x_pt)
        }
    });
    blocks
}

impl HybridRenderer {
    pub fn ocr_scan_and_apply(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        opts: &OcrOptions,
        hint_fonts: &[String],
    ) -> Result<(Vec<u8>, OcrPageReport), RenderError> {
        let dpi = opts.dpi.clamp(120, 400);
        let mut frame = self.render_page_at_dpi(pdf_bytes, page_index, dpi, false)?;

        let loaded_doc = lopdf::Document::load_mem(pdf_bytes).map_err(pede_ef_core::CoreError::from)?;
        let pid = pede_ef_core::ops::page_id_at(&loaded_doc, page_index)?;
        let [mx0, my0, mx1, my1] = page_media_box(&loaded_doc, pid);
        let page_w_pt = (mx1 - mx0).abs().max(1.0);
        let page_h_pt = (my1 - my0).abs().max(1.0);

        let (ocr_frame, span_w_pt, span_h_pt, crop_offset_pt) =
            if let Some([cx, cy, cw, ch]) = opts.crop_rect_pt {
                let fw = frame.width as f64;
                let fh = frame.height as f64;
                let px0 = (((cx - mx0.min(mx1)) / page_w_pt) * fw).floor().clamp(0.0, fw - 2.0) as u32;
                let px1 = ((((cx + cw) - mx0.min(mx1)) / page_w_pt) * fw).ceil().clamp((px0 + 1) as f64, fw) as u32;
                let py0 = ((1.0 - ((cy + ch) - my0.min(my1)) / page_h_pt) * fh).floor().clamp(0.0, fh - 2.0) as u32;
                let py1 = ((1.0 - (cy - my0.min(my1)) / page_h_pt) * fh).ceil().clamp((py0 + 1) as f64, fh) as u32;

                let full_img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
                    .ok_or_else(|| RenderError::Render("Invalid RGBA frame for OCR crop".into()))?;
                let cropped = DynamicImage::ImageRgba8(full_img)
                    .crop_imm(px0, py0, (px1 - px0).max(2), (py1 - py0).max(2))
                    .to_rgba8();
                let cropped_frame = CachedFrame {
                    width: cropped.width(),
                    height: cropped.height(),
                    rgba: cropped.into_raw(),
                    used_pdfium: frame.used_pdfium,
                };
                (cropped_frame, cw.max(1.0), ch.max(1.0), (cx, cy))
            } else {
                frame.used_pdfium = true;
                (frame, page_w_pt, page_h_pt, (mx0.min(mx1), my0.min(my1)))
            };

        let (lang_used, raw_lines) = run_ocr_enhanced(&ocr_frame, opts.language.as_deref())?;
        let blocks = arrange_and_style_ocr_blocks(
            &raw_lines,
            &ocr_frame,
            span_w_pt,
            span_h_pt,
            crop_offset_pt,
            hint_fonts,
        );
        let full_text = blocks
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        // Determine dominant style across recognized blocks for nearest-similar font recommendations
        let serif_votes = blocks.iter().filter(|b| b.font_name.contains("Times")).count();
        let mono_votes = blocks.iter().filter(|b| b.font_name.contains("Courier")).count();
        let bold_votes = blocks.iter().filter(|b| b.font_name.contains("Bold")).count();
        let dom_mono = mono_votes * 2 > blocks.len().max(1);
        let dom_serif = !dom_mono && serif_votes * 2 >= blocks.len().max(1);
        let dom_bold = bold_votes * 2 > blocks.len().max(1);
        let suggested_fonts = suggest_similar_fonts(
            dom_serif,
            dom_mono,
            dom_bold,
            &opts.system_font_candidates,
            hint_fonts,
        );

        let effective_mode = if opts.mode != OcrMode::ApproximateFont {
            opts.mode
        } else if opts.generate_vector_font {
            OcrMode::GenerateVectorFont
        } else {
            OcrMode::ApproximateFont
        };

        let mut generated_font_ttf: Option<Vec<u8>> = None;
        let mut generated_font_chars: Vec<char> = Vec::new();
        if effective_mode == OcrMode::GenerateVectorFont && !blocks.is_empty() {
            let synth = crate::glyph_font::generate_vector_aware_glyph_ttf(
                &loaded_doc,
                page_index,
                &ocr_frame,
                span_w_pt,
                span_h_pt,
                crop_offset_pt,
                &raw_lines,
                &format!("PedeEfScanP{}", page_index + 1),
            )
            .or_else(|_| {
                let bitmaps = crate::glyph_font::extract_char_bitmaps_from_ocr(&ocr_frame, &raw_lines);
                crate::glyph_font::generate_scanned_glyph_ttf(&bitmaps, "PedeEfScanFont")
            });
            if let Ok(s) = synth {
                generated_font_chars = s.captured_chars;
                generated_font_ttf = Some(s.ttf_bytes);
            }
        }

        let mut generated_atlas: Option<crate::glyph_atlas::ScannedGlyphAtlas> = None;
        let mut atlas_fields: Vec<OcrAtlasFieldMeta> = Vec::new();

        if blocks.is_empty() {
            return Ok((
                pdf_bytes.to_vec(),
                OcrPageReport {
                    page_index,
                    blocks,
                    full_text,
                    language_used: lang_used,
                    suggested_fonts,
                    generated_font_ttf,
                    generated_font_chars,
                    generated_atlas,
                    atlas_fields,
                },
            ));
        }

        let new_bytes = if effective_mode == OcrMode::CroppedGlyphAtlas {
            let atlas = crate::glyph_atlas::build_glyph_atlas_from_ocr(
                &ocr_frame,
                &raw_lines,
                page_index,
                dpi,
                0,
                format!("Scan Atlas P{}", page_index + 1),
            );
            let fw = ocr_frame.width.max(1) as f64;
            let fh = ocr_frame.height.max(1) as f64;
            let mut mutated = pdf_bytes.to_vec();

            if let Some(mutex) = PDFIUM_INSTANCE.get().filter(|_| self.pdfium_available) {
                let pdfium = mutex
                    .lock()
                    .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
                let doc = pdfium
                    .load_pdf_from_byte_slice(pdf_bytes, None)
                    .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;
                {
                    let mut page = doc
                        .pages()
                        .get(page_index as PdfPageIndex)
                        .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
                    for blk in &blocks {
                        let px0 = (((blk.x_pt - crop_offset_pt.0) / span_w_pt) * fw)
                            .floor()
                            .clamp(0.0, fw - 2.0) as u32;
                        let px1 = ((((blk.x_pt + blk.width_pt) - crop_offset_pt.0) / span_w_pt) * fw)
                            .ceil()
                            .clamp((px0 + 2) as f64, fw) as u32;
                        let py0 = ((1.0 - ((blk.y_pt + blk.height_pt) - crop_offset_pt.1) / span_h_pt) * fh)
                            .floor()
                            .clamp(0.0, fh - 2.0) as u32;
                        let py1 = ((1.0 - (blk.y_pt - crop_offset_pt.1) / span_h_pt) * fh)
                            .ceil()
                            .clamp((py0 + 2) as f64, fh) as u32;
                        let pw_px = (px1 - px0).max(2);
                        let ph_px = (py1 - py0).max(2);

                        // 1) Clone nearby background texture to erase existing scanned ink seamlessly
                        if opts.replace_background {
                            let bg_png = crate::glyph_atlas::clone_background_patch_for_rect(
                                &ocr_frame, px0, py0, pw_px, ph_px,
                            );
                            if let Ok(bg_img) = image::load_from_memory(&bg_png) {
                                let _ = page.objects_mut().create_image_object(
                                    PdfPoints::new((blk.x_pt - 1.0) as f32),
                                    PdfPoints::new((blk.y_pt - 1.0) as f32),
                                    &bg_img,
                                    Some(PdfPoints::new((blk.width_pt + 2.0) as f32)),
                                    Some(PdfPoints::new((blk.height_pt + 2.0) as f32)),
                                );
                            }
                        }

                        // 2) Render cropped background-free original line pixels (falls back to atlas composer)
                        let mut text_obj_idx = None;
                        let line_crop = crate::glyph_atlas::extract_clean_line_crop_png(
                            &ocr_frame, px0, py0, pw_px, ph_px,
                        );
                        let rendered_opt = if let Some(png) = line_crop {
                            Some((png, pw_px, ph_px))
                        } else {
                            crate::glyph_atlas::render_atlas_text_to_png(&atlas, &blk.text, ph_px)
                        };
                        if let Some((txt_png, tw_px, th_px)) = rendered_opt {
                            if let Ok(txt_img) = image::load_from_memory(&txt_png) {
                                let ratio = (tw_px as f64 / th_px.max(1) as f64).max(0.2);
                                let target_w_pt = blk.height_pt.max(6.0) * ratio;
                                let idx_before = page.objects().len();
                                if page
                                    .objects_mut()
                                    .create_image_object(
                                        PdfPoints::new(blk.x_pt as f32),
                                        PdfPoints::new(blk.y_pt as f32),
                                        &txt_img,
                                        Some(PdfPoints::new(target_w_pt as f32)),
                                        Some(PdfPoints::new(blk.height_pt.max(6.0) as f32)),
                                    )
                                    .is_ok()
                                {
                                    text_obj_idx = Some(idx_before);
                                }
                            }
                        }
                        atlas_fields.push(OcrAtlasFieldMeta {
                            x_pt: blk.x_pt,
                            y_pt: blk.y_pt,
                            width_pt: blk.width_pt,
                            height_pt: blk.height_pt,
                            text: blk.text.clone(),
                            font_size_pt: blk.font_size_pt,
                            text_image_obj_idx: text_obj_idx,
                        });
                    }
                    page.regenerate_content()
                        .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
                }
                mutated = doc
                    .save_to_bytes()
                    .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))?;
            }
            generated_atlas = Some(atlas);
            mutated
        } else if let Some(mutex) = PDFIUM_INSTANCE.get().filter(|_| self.pdfium_available) {
            let pdfium = mutex
                .lock()
                .map_err(|_| RenderError::Render("PDFium mutex poisoned".into()))?;
            let mut doc = pdfium
                .load_pdf_from_byte_slice(pdf_bytes, None)
                .map_err(|e| RenderError::Render(format!("PDFium load error: {e}")))?;

            let active_ttf = generated_font_ttf
                .as_deref()
                .or(opts.custom_font_ttf.as_deref());
            let embedded_tok = active_ttf.and_then(|ttf| {
                doc.fonts_mut().load_true_type_from_bytes(ttf, false).ok()
            });
            let captured_set: std::collections::BTreeSet<char> =
                generated_font_chars.iter().copied().collect();

            {
                let mut page = doc
                    .pages()
                    .get(page_index as PdfPageIndex)
                    .map_err(|e| RenderError::Render(format!("Page load error: {e}")))?;
                for blk in &blocks {
                    if opts.replace_background {
                        let pad = 1.0_f32;
                        let r = PdfRect::new_from_values(
                            (blk.y_pt as f32) - pad,
                            (blk.x_pt as f32) - pad,
                            ((blk.y_pt + blk.height_pt) as f32) + pad,
                            ((blk.x_pt + blk.width_pt) as f32) + pad,
                        );
                        let bg = PdfColor::new(blk.bg_rgb[0], blk.bg_rgb[1], blk.bg_rgb[2], 255);
                        let _ = page.objects_mut().create_path_object_rect(r, None, None, Some(bg));
                    }
                    let use_embedded = embedded_tok.is_some()
                        && (captured_set.is_empty()
                            || blk
                                .text
                                .chars()
                                .filter(|c| !c.is_whitespace())
                                .all(|c| captured_set.contains(&c)));
                    let tok = if use_embedded {
                        embedded_tok.unwrap()
                    } else {
                        let chosen = opts
                            .preferred_font_family
                            .as_deref()
                            .unwrap_or(&blk.font_name);
                        pick_builtin_pdfium_font(&mut doc, chosen)
                    };
                    if let Ok(mut tobj) = page.objects_mut().create_text_object(
                        PdfPoints::new(blk.x_pt as f32),
                        PdfPoints::new((blk.y_pt + blk.height_pt * 0.14) as f32),
                        &blk.text,
                        tok,
                        PdfPoints::new(blk.font_size_pt),
                    ) {
                        let alpha = if opts.mimic_scan_appearance { 242 } else { 255 };
                        let _ = tobj.set_fill_color(PdfColor::new(
                            blk.text_rgb[0],
                            blk.text_rgb[1],
                            blk.text_rgb[2],
                            alpha,
                        ));
                        // In scan-mimic mode, match horizontal width to the original scanned word span
                        if opts.mimic_scan_appearance && blk.width_pt > 6.0 {
                            if let Ok(cur_r) = tobj.bounds().map(|q| q.to_rect()) {
                                let cur_w = cur_r.width().value as f64;
                                if cur_w > 2.0 {
                                    let sx = (blk.width_pt / cur_w).clamp(0.72, 1.38) as f32;
                                    if (sx - 1.0).abs() > 0.03 {
                                        let lx = cur_r.left().value;
                                        let by = cur_r.bottom().value;
                                        let _ = tobj.scale(sx, 1.0);
                                        if let Ok(after_r) = tobj.bounds().map(|q| q.to_rect()) {
                                            let _ = tobj.translate(
                                                PdfPoints::new(lx - after_r.left().value),
                                                PdfPoints::new(by - after_r.bottom().value),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                page.regenerate_content()
                    .map_err(|e| RenderError::Render(format!("Content regeneration failed: {e}")))?;
            }
            doc.save_to_bytes()
                .map_err(|e| RenderError::Render(format!("PDFium save failed: {e}")))?
        } else {
            let mut doc = loaded_doc;
            for blk in &blocks {
                let spec = TextBoxSpec {
                    x_pt: blk.x_pt,
                    y_pt: blk.y_pt,
                    width_pt: blk.width_pt.max(12.0),
                    height_pt: blk.height_pt.max(10.0),
                    text: blk.text.clone(),
                    font_name: blk.font_name.clone(),
                    font_size: blk.font_size_pt as f64,
                    color_rgb: blk.text_rgb,
                    bg_color_rgb: opts.replace_background.then_some(blk.bg_rgb),
                    border_color_rgb: None,
                    rotation_deg: 0.0,
                    align: TextAlign::Left,
                };
                add_text_box(&mut doc, page_index, &spec)?;
            }
            pede_ef_core::ops::export::save_document_to_bytes(&mut doc)?
        };

        Ok((
            new_bytes,
            OcrPageReport {
                page_index,
                blocks,
                full_text,
                language_used: lang_used,
                suggested_fonts,
                generated_font_ttf,
                generated_font_chars,
                generated_atlas,
                atlas_fields,
            },
        ))
    }

    /// PowerToys-style temporary Box OCR scan: extracts positioned words for selection/copying
    /// without mutating the PDF.
    pub fn ocr_box_preview(
        &self,
        pdf_bytes: &[u8],
        page_index: usize,
        crop_rect_pt: [f64; 4],
        dpi: u32,
        language: Option<&str>,
    ) -> Result<BoxOcrResult, RenderError> {
        let dpi = dpi.clamp(120, 400);
        let frame = self.render_page_at_dpi(pdf_bytes, page_index, dpi, false)?;
        let loaded_doc = lopdf::Document::load_mem(pdf_bytes).map_err(pede_ef_core::CoreError::from)?;
        let pid = pede_ef_core::ops::page_id_at(&loaded_doc, page_index)?;
        let [mx0, my0, mx1, my1] = page_media_box(&loaded_doc, pid);
        let page_w_pt = (mx1 - mx0).abs().max(1.0);
        let page_h_pt = (my1 - my0).abs().max(1.0);
        let [cx, cy, cw, ch] = crop_rect_pt;
        let fw = frame.width as f64;
        let fh = frame.height as f64;

        let px0 = (((cx - mx0.min(mx1)) / page_w_pt) * fw).floor().clamp(0.0, fw - 2.0) as u32;
        let px1 = ((((cx + cw) - mx0.min(mx1)) / page_w_pt) * fw).ceil().clamp((px0 + 1) as f64, fw) as u32;
        let py0 = ((1.0 - ((cy + ch) - my0.min(my1)) / page_h_pt) * fh).floor().clamp(0.0, fh - 2.0) as u32;
        let py1 = ((1.0 - (cy - my0.min(my1)) / page_h_pt) * fh).ceil().clamp((py0 + 1) as f64, fh) as u32;

        let full_img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba)
            .ok_or_else(|| RenderError::Render("Invalid RGBA frame for Box OCR".into()))?;
        let cropped = DynamicImage::ImageRgba8(full_img)
            .crop_imm(px0, py0, (px1 - px0).max(2), (py1 - py0).max(2))
            .to_rgba8();

        let cw_px = cropped.width().max(1) as f64;
        let ch_px = cropped.height().max(1) as f64;
        let crop_frame = CachedFrame {
            width: cropped.width(),
            height: cropped.height(),
            rgba: cropped.into_raw(),
            used_pdfium: frame.used_pdfium,
        };

        let (lang_used, raw_lines) = run_ocr_enhanced(&crop_frame, language)?;
        let mut words = Vec::new();
        let mut line_strings = Vec::new();

        for (line_idx, line) in raw_lines.iter().enumerate() {
            let mut l_parts = Vec::new();
            for w in &line.words {
                let t = w.text.trim();
                if t.is_empty() {
                    continue;
                }
                l_parts.push(t);
                let x_pt = cx + (w.x_px / cw_px) * cw.max(1.0);
                let w_pt = (w.w_px / cw_px) * cw.max(1.0);
                let h_pt = (w.h_px / ch_px) * ch.max(1.0);
                let y_pt = cy + ch.max(1.0) - ((w.y_px + w.h_px) / ch_px) * ch.max(1.0);
                words.push(BoxOcrWord {
                    text: t.to_string(),
                    line_index: line_idx,
                    x_pt,
                    y_pt,
                    width_pt: w_pt,
                    height_pt: h_pt,
                });
            }
            if !l_parts.is_empty() {
                line_strings.push(l_parts.join(" "));
            }
        }

        Ok(BoxOcrResult {
            page_index,
            box_rect_pt: crop_rect_pt,
            words,
            full_text: line_strings.join("\n"),
            language_used: lang_used,
        })
    }
}

/// Upscale small scans, normalize contrast (2nd..92nd percentile stretch), and sharpen strokes
/// before passing pixels to WinRT OCR; coordinates are scaled cleanly back to `frame` space.
fn run_ocr_enhanced(
    frame: &CachedFrame,
    language: Option<&str>,
) -> Result<(String, Vec<RawOcrLine>), RenderError> {
    let fw = frame.width.max(1);
    let fh = frame.height.max(1);
    let img = RgbaImage::from_raw(fw, fh, frame.rgba.clone())
        .ok_or_else(|| RenderError::Render("Invalid RGBA frame for OCR".into()))?;

    let scale_target = if fh < 48 || fw < 160 {
        3.0_f64
    } else if fw.max(fh) < 1600 {
        2.0_f64
    } else {
        1.0_f64
    };
    let cap_scale = (3600.0 / (fw.max(fh) as f64)).min(scale_target).max(1.0);
    let up_w = ((fw as f64) * cap_scale).round().max(1.0) as u32;
    let up_h = ((fh as f64) * cap_scale).round().max(1.0) as u32;
    let sx = up_w as f64 / fw as f64;
    let sy = up_h as f64 / fh as f64;

    let working = if up_w != fw || up_h != fh {
        image::imageops::resize(&img, up_w, up_h, image::imageops::FilterType::CatmullRom)
    } else {
        img
    };

    let n_px = (up_w * up_h) as usize;
    let mut lums = Vec::with_capacity(n_px);
    let mut hist = [0u32; 256];
    let raw = working.as_raw();
    for px in raw.chunks_exact(4) {
        let l = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
            .round()
            .clamp(0.0, 255.0) as u8;
        lums.push(l);
        hist[l as usize] += 1;
    }

    let p2_target = (n_px as u32) / 50;
    let p92_target = ((n_px as u32) * 92) / 100;
    let mut acc = 0u32;
    let mut lo = 0u8;
    let mut hi = 255u8;
    let mut got_lo = false;
    for (v, &cnt) in hist.iter().enumerate() {
        acc += cnt;
        if !got_lo && acc >= p2_target {
            lo = v as u8;
            got_lo = true;
        }
        if acc >= p92_target {
            hi = v as u8;
            break;
        }
    }

    // Contrast-stretch + gentle 3x3 unsharp mask when dynamic range can benefit
    let mut out_rgba = raw.to_vec();
    let uw = up_w as usize;
    let uh = up_h as usize;
    let span = (hi as f32 - lo as f32).max(16.0);
    if hi > lo + 12 {
        let mut stretched = vec![0.0_f32; n_px];
        for (i, &l) in lums.iter().enumerate() {
            stretched[i] = (((l as f32 - lo as f32) / span) * 245.0 + 8.0).clamp(0.0, 255.0);
        }
        for y in 0..uh {
            for x in 0..uw {
                let c = stretched[y * uw + x];
                let sharp = if x > 0 && x + 1 < uw && y > 0 && y + 1 < uh {
                    let blur = (stretched[(y - 1) * uw + (x - 1)]
                        + stretched[(y - 1) * uw + x]
                        + stretched[(y - 1) * uw + (x + 1)]
                        + stretched[y * uw + (x - 1)]
                        + c
                        + stretched[y * uw + (x + 1)]
                        + stretched[(y + 1) * uw + (x - 1)]
                        + stretched[(y + 1) * uw + x]
                        + stretched[(y + 1) * uw + (x + 1)])
                        / 9.0;
                    (c + 0.50 * (c - blur)).round().clamp(0.0, 255.0) as u8
                } else {
                    c.round().clamp(0.0, 255.0) as u8
                };
                let dst = (y * uw + x) * 4;
                out_rgba[dst] = sharp;
                out_rgba[dst + 1] = sharp;
                out_rgba[dst + 2] = sharp;
                out_rgba[dst + 3] = 255;
            }
        }
    }

    let mut png_bytes = Vec::new();
    image::codecs::png::PngEncoder::new(Cursor::new(&mut png_bytes))
        .write_image(&out_rgba, up_w, up_h, image::ColorType::Rgba8.into())
        .map_err(|e| RenderError::Render(format!("PNG encode error for OCR: {e}")))?;

    let (lang_used, mut lines) = run_winrt_ocr_on_png(&png_bytes, language)?;
    if (sx - 1.0).abs() > 1e-4 || (sy - 1.0).abs() > 1e-4 {
        for line in &mut lines {
            for w in &mut line.words {
                w.x_px /= sx;
                w.w_px /= sx;
                w.y_px /= sy;
                w.h_px /= sy;
            }
        }
    }
    Ok((lang_used, lines))
}
