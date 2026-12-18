//! QR code and 1D/2D barcode scanning (QR, Data Matrix, Aztec, PDF417, EAN/UPC, Code 39/93/128, ITF, Codabar...)
//! powered by `rxing` (pure Rust ZXing port).

use image::{DynamicImage, GenericImageView, GrayImage, Luma};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CodeContentKind {
    Url,
    Email,
    Phone,
    Sms,
    Wifi,
    Contact,
    Geo,
    Text,
}

impl CodeContentKind {
    pub fn label(self) -> &'static str {
        match self {
            CodeContentKind::Url => "Web link",
            CodeContentKind::Email => "Email",
            CodeContentKind::Phone => "Phone",
            CodeContentKind::Sms => "SMS",
            CodeContentKind::Wifi => "Wi-Fi network",
            CodeContentKind::Contact => "Contact card",
            CodeContentKind::Geo => "Location",
            CodeContentKind::Text => "Text",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecodedCode {
    /// e.g. `QR_CODE`, `EAN_13`, `CODE_128`, `DATA_MATRIX`.
    pub format: String,
    pub is_qr: bool,
    pub text: String,
    pub kind: CodeContentKind,
    /// A clickable/openable URI when the payload is (or implies) a link.
    pub link: Option<String>,
}

pub fn classify_code_text(text: &str) -> (CodeContentKind, Option<String>) {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ftp://") {
        (CodeContentKind::Url, Some(t.to_string()))
    } else if lower.starts_with("www.") && !t.contains(char::is_whitespace) {
        (CodeContentKind::Url, Some(format!("https://{t}")))
    } else if lower.starts_with("mailto:") {
        (CodeContentKind::Email, Some(t.to_string()))
    } else if lower.starts_with("tel:") {
        (CodeContentKind::Phone, Some(t.to_string()))
    } else if lower.starts_with("sms:") || lower.starts_with("smsto:") {
        (CodeContentKind::Sms, Some(t.to_string()))
    } else if lower.starts_with("geo:") {
        (CodeContentKind::Geo, Some(t.to_string()))
    } else if lower.starts_with("wifi:") {
        (CodeContentKind::Wifi, None)
    } else if lower.starts_with("begin:vcard") || lower.starts_with("mecard:") {
        (CodeContentKind::Contact, None)
    } else {
        (CodeContentKind::Text, None)
    }
}

fn flatten_on_white(img: &DynamicImage) -> GrayImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = GrayImage::new(w, h);
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let lum = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        let v = lum * a + 255.0 * (1.0 - a);
        out.put_pixel(x, y, Luma([v.round().clamp(0.0, 255.0) as u8]));
    }
    out
}

/// Add a white quiet zone around the image (cropped QR codes are very common in PDFs).
fn with_quiet_zone(g: &GrayImage, margin: u32) -> GrayImage {
    let (w, h) = g.dimensions();
    let mut out = GrayImage::from_pixel(w + margin * 2, h + margin * 2, Luma([255]));
    image::imageops::overlay(&mut out, g, margin as i64, margin as i64);
    out
}

fn decode_variant(g: &GrayImage, found: &mut Vec<DecodedCode>) {
    let (w, h) = g.dimensions();
    let luma = g.as_raw().clone();
    let mut results = rxing::helpers::detect_multiple_in_luma(luma.clone(), w, h).unwrap_or_default();
    if results.is_empty() {
        if let Ok(single) = rxing::helpers::detect_in_luma(luma, w, h, None) {
            results.push(single);
        }
    }
    for r in results {
        let text = r.getText().to_string();
        if text.is_empty() {
            continue;
        }
        let format = format!("{:?}", r.getBarcodeFormat());
        if found.iter().any(|f| f.format == format && f.text == text) {
            continue;
        }
        let (kind, link) = classify_code_text(&text);
        found.push(DecodedCode {
            is_qr: format.to_ascii_uppercase().contains("QR"),
            format,
            text,
            kind,
            link,
        });
    }
}

/// Try several preprocessing variants (original / quiet zone / upscaled / downscaled / inverted)
/// and return every unique QR code or barcode found in the image.
pub fn scan_codes_in_image(img: &DynamicImage) -> Vec<DecodedCode> {
    let base = flatten_on_white(img);
    let (w, h) = base.dimensions();
    if w < 8 || h < 8 {
        return Vec::new();
    }
    let mut found: Vec<DecodedCode> = Vec::new();
    let padded = with_quiet_zone(&base, (w.max(h) / 8).clamp(12, 80));

    let mut variants: Vec<GrayImage> = vec![padded.clone(), base.clone()];
    let longest = w.max(h);
    if longest < 700 {
        let scale = (900 / longest.max(1)).clamp(2, 5);
        variants.push(image::imageops::resize(
            &padded,
            padded.width() * scale,
            padded.height() * scale,
            image::imageops::FilterType::Nearest,
        ));
    } else if longest > 1800 {
        let nw = (padded.width() / 2).max(1);
        let nh = (padded.height() / 2).max(1);
        variants.push(image::imageops::resize(&padded, nw, nh, image::imageops::FilterType::Triangle));
    }
    for v in &variants {
        decode_variant(v, &mut found);
        if !found.is_empty() {
            return found;
        }
    }
    // Inverted (light-on-dark) codes
    for v in &variants {
        let mut inv = v.clone();
        image::imageops::invert(&mut inv);
        decode_variant(&inv, &mut found);
        if !found.is_empty() {
            return found;
        }
    }
    // Sharpened contrast stretch as a last resort for faded scans
    let mut hc = padded.clone();
    for p in hc.pixels_mut() {
        p.0[0] = if p.0[0] < 140 { 0 } else { 255 };
    }
    decode_variant(&hc, &mut found);
    found
}

pub fn scan_codes_in_bytes(bytes: &[u8]) -> Vec<DecodedCode> {
    match image::load_from_memory(bytes) {
        Ok(img) => scan_codes_in_image(&img),
        Err(_) => Vec::new(),
    }
}

pub fn scan_codes_in_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<DecodedCode> {
    if let Some(buf) = image::RgbaImage::from_raw(width, height, rgba.to_vec()) {
        scan_codes_in_image(&DynamicImage::ImageRgba8(buf))
    } else {
        Vec::new()
    }
}

/// Convenience used by tests: tiny dimension helper.
pub fn image_dims(img: &DynamicImage) -> (u32, u32) {
    img.dimensions()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageEncoder;

    fn code39_pattern(ch: char) -> [u8; 9] {
        // 9 widths: bar, space, bar, space, bar, space, bar, space, bar (1=narrow, 3=wide)
        match ch {
            '*' => [1, 3, 1, 1, 3, 1, 3, 1, 1],
            '0' => [1, 1, 1, 3, 3, 1, 3, 1, 1],
            '1' => [3, 1, 1, 3, 1, 1, 1, 1, 3],
            '2' => [1, 1, 3, 3, 1, 1, 1, 1, 3],
            '3' => [3, 1, 3, 3, 1, 1, 1, 1, 1],
            '4' => [1, 1, 1, 3, 3, 1, 1, 1, 3],
            'D' => [1, 1, 1, 1, 3, 3, 3, 1, 1],
            'E' => [3, 1, 1, 1, 3, 1, 3, 1, 1],
            'F' => [1, 1, 3, 1, 3, 1, 3, 1, 1],
            'P' => [1, 1, 3, 3, 1, 1, 3, 1, 1],
            '-' => [1, 3, 1, 1, 1, 1, 3, 1, 3],
            _ => panic!("unsupported test char"),
        }
    }

    fn render_code39_png(payload: &str) -> Vec<u8> {
        let full = format!("*{payload}*");
        let unit = 3u32;
        let quiet = 30u32;
        let height = 90u32;
        let mut runs: Vec<(bool, u32)> = vec![(false, quiet)];
        for (idx, ch) in full.chars().enumerate() {
            if idx > 0 {
                runs.push((false, unit));
            }
            for (el_idx, &w) in code39_pattern(ch).iter().enumerate() {
                runs.push((el_idx % 2 == 0, (w as u32) * unit));
            }
        }
        runs.push((false, quiet));
        let total_w: u32 = runs.iter().map(|(_, w)| *w).sum();
        let mut img = GrayImage::from_pixel(total_w, height, Luma([255]));
        let mut x = 0u32;
        for (is_bar, w) in runs {
            if is_bar {
                for py in 12..(height - 12) {
                    for px in x..(x + w) {
                        img.put_pixel(px, py, Luma([0]));
                    }
                }
            }
            x += w;
        }
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&img.into_raw(), total_w, height, image::ExtendedColorType::L8)
            .unwrap();
        png
    }

    #[test]
    fn barcode_scanning_decodes_code39_and_classifies_content() {
        let png = render_code39_png("0123");
        let hits = scan_codes_in_bytes(&png);
        assert!(!hits.is_empty(), "Expected CODE_39 decode hit");
        assert!(!hits[0].is_qr);
        assert_eq!(hits[0].text, "0123");

        let (kind, link) = classify_code_text("https://github.com/example/pede-ef");
        assert_eq!(kind, CodeContentKind::Url);
        assert_eq!(link.as_deref(), Some("https://github.com/example/pede-ef"));
    }

    #[test]
    fn generates_and_roundtrips_qr_code128_datamatrix_and_aztec() {
        for fmt in [
            CodeGenFormat::QrCode,
            CodeGenFormat::Code128,
            CodeGenFormat::DataMatrix,
            CodeGenFormat::Aztec,
        ] {
            let generated = generate_code_image(&CodeGenOptions {
                format: fmt,
                payload: fmt.sample_payload().into(),
                width_px: if fmt.is_2d() { 260 } else { 320 },
                height_px: if fmt.is_2d() { 260 } else { 110 },
                margin: 4,
                error_correction: QrErrorCorrection::M,
                fg_rgba: [0, 0, 0, 255],
                bg_rgba: [255, 255, 255, 255],
                transparent_bg: false,
            })
            .expect("code generation should succeed");
            assert!(generated.width > 0 && generated.height > 0);
            assert!(generated.svg.contains("<svg") && generated.svg.contains("<path"));
            let hits = scan_codes_in_bytes(&generated.png_bytes);
            assert!(
                hits.iter().any(|h| h.text == fmt.sample_payload()),
                "Round-trip decode failed for {:?}: got {:?}",
                fmt,
                hits
            );
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CodeGenFormat {
    #[default]
    QrCode,
    Aztec,
    DataMatrix,
    Pdf417,
    Code128,
    Code39,
    Code93,
    Codabar,
    Ean13,
    Ean8,
    UpcA,
    UpcE,
    Itf,
    Telepen,
}

impl CodeGenFormat {
    pub fn all() -> &'static [CodeGenFormat] {
        &[
            CodeGenFormat::QrCode,
            CodeGenFormat::Aztec,
            CodeGenFormat::DataMatrix,
            CodeGenFormat::Pdf417,
            CodeGenFormat::Code128,
            CodeGenFormat::Code39,
            CodeGenFormat::Code93,
            CodeGenFormat::Codabar,
            CodeGenFormat::Ean13,
            CodeGenFormat::Ean8,
            CodeGenFormat::UpcA,
            CodeGenFormat::UpcE,
            CodeGenFormat::Itf,
            CodeGenFormat::Telepen,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            CodeGenFormat::QrCode => "QR Code (2D)",
            CodeGenFormat::Aztec => "Aztec (2D)",
            CodeGenFormat::DataMatrix => "Data Matrix (2D)",
            CodeGenFormat::Pdf417 => "PDF417 (2D Stacked)",
            CodeGenFormat::Code128 => "Code 128 (1D)",
            CodeGenFormat::Code39 => "Code 39 (1D)",
            CodeGenFormat::Code93 => "Code 93 (1D)",
            CodeGenFormat::Codabar => "Codabar (1D)",
            CodeGenFormat::Ean13 => "EAN-13 (1D)",
            CodeGenFormat::Ean8 => "EAN-8 (1D)",
            CodeGenFormat::UpcA => "UPC-A (1D)",
            CodeGenFormat::UpcE => "UPC-E (1D)",
            CodeGenFormat::Itf => "ITF / Interleaved 2of5",
            CodeGenFormat::Telepen => "Telepen (1D)",
        }
    }

    pub fn is_2d(self) -> bool {
        matches!(
            self,
            CodeGenFormat::QrCode | CodeGenFormat::Aztec | CodeGenFormat::DataMatrix
        )
    }

    pub fn rxing_format(self) -> rxing::BarcodeFormat {
        match self {
            CodeGenFormat::QrCode => rxing::BarcodeFormat::QR_CODE,
            CodeGenFormat::Aztec => rxing::BarcodeFormat::AZTEC,
            CodeGenFormat::DataMatrix => rxing::BarcodeFormat::DATA_MATRIX,
            CodeGenFormat::Pdf417 => rxing::BarcodeFormat::PDF_417,
            CodeGenFormat::Code128 => rxing::BarcodeFormat::CODE_128,
            CodeGenFormat::Code39 => rxing::BarcodeFormat::CODE_39,
            CodeGenFormat::Code93 => rxing::BarcodeFormat::CODE_93,
            CodeGenFormat::Codabar => rxing::BarcodeFormat::CODABAR,
            CodeGenFormat::Ean13 => rxing::BarcodeFormat::EAN_13,
            CodeGenFormat::Ean8 => rxing::BarcodeFormat::EAN_8,
            CodeGenFormat::UpcA => rxing::BarcodeFormat::UPC_A,
            CodeGenFormat::UpcE => rxing::BarcodeFormat::UPC_E,
            CodeGenFormat::Itf => rxing::BarcodeFormat::ITF,
            CodeGenFormat::Telepen => rxing::BarcodeFormat::TELEPEN,
        }
    }

    pub fn sample_payload(self) -> &'static str {
        match self {
            CodeGenFormat::QrCode | CodeGenFormat::Aztec | CodeGenFormat::Pdf417 => {
                "https://github.com/Yada912/pede-ef"
            }
            CodeGenFormat::DataMatrix => "PEDE-EF-DM-2026",
            CodeGenFormat::Code128 | CodeGenFormat::Code93 | CodeGenFormat::Telepen => "PEDE-EF-128",
            CodeGenFormat::Code39 => "PEDEEF123",
            CodeGenFormat::Codabar => "A123456B",
            CodeGenFormat::Ean13 => "5901234123457",
            CodeGenFormat::Ean8 => "96385074",
            CodeGenFormat::UpcA => "012345678905",
            CodeGenFormat::UpcE => "01234565",
            CodeGenFormat::Itf => "1234567890",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum QrErrorCorrection {
    L,
    #[default]
    M,
    Q,
    H,
}

impl QrErrorCorrection {
    pub fn as_str(self) -> &'static str {
        match self {
            QrErrorCorrection::L => "L",
            QrErrorCorrection::M => "M",
            QrErrorCorrection::Q => "Q",
            QrErrorCorrection::H => "H",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeGenOptions {
    pub format: CodeGenFormat,
    pub payload: String,
    pub width_px: u32,
    pub height_px: u32,
    pub margin: u32,
    pub error_correction: QrErrorCorrection,
    pub fg_rgba: [u8; 4],
    pub bg_rgba: [u8; 4],
    pub transparent_bg: bool,
}

impl Default for CodeGenOptions {
    fn default() -> Self {
        Self {
            format: CodeGenFormat::QrCode,
            payload: "https://github.com/Yada912/pede-ef".into(),
            width_px: 280,
            height_px: 280,
            margin: 2,
            error_correction: QrErrorCorrection::M,
            fg_rgba: [0, 0, 0, 255],
            bg_rgba: [255, 255, 255, 255],
            transparent_bg: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct GeneratedCode {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub png_bytes: Vec<u8>,
    pub svg: String,
}

pub fn build_wifi_payload(ssid: &str, password: &str, auth: &str, hidden: bool) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(':', "\\:");
    let t = if auth.is_empty() { "WPA" } else { auth };
    format!(
        "WIFI:T:{t};S:{};P:{};H:{};;",
        esc(ssid),
        esc(password),
        if hidden { "true" } else { "false" }
    )
}

pub fn build_vcard_payload(name: &str, org: &str, phone: &str, email: &str, url: &str) -> String {
    format!(
        "BEGIN:VCARD\nVERSION:3.0\nFN:{name}\nORG:{org}\nTEL:{phone}\nEMAIL:{email}\nURL:{url}\nEND:VCARD"
    )
}

pub fn build_email_payload(to: &str, subject: &str, body: &str) -> String {
    if subject.is_empty() && body.is_empty() {
        format!("mailto:{to}")
    } else {
        format!("mailto:{to}?subject={subject}&body={body}")
    }
}

pub fn build_sms_payload(phone: &str, msg: &str) -> String {
    if msg.is_empty() {
        format!("smsto:{phone}")
    } else {
        format!("smsto:{phone}:{msg}")
    }
}

pub fn build_geo_payload(lat: &str, lon: &str) -> String {
    format!("geo:{lat},{lon}")
}

/// Encodes any supported 1D/2D code into RGBA pixels, crisp PNG bytes, and a compact SVG path.
pub fn generate_code_image(opts: &CodeGenOptions) -> Result<GeneratedCode, String> {
    use image::ImageEncoder;
    use rxing::{EncodeHintValue, EncodeHints, MultiFormatWriter, Writer};

    let payload = opts.payload.trim();
    if payload.is_empty() {
        return Err("Payload cannot be empty".into());
    }
    let req_w = opts.width_px.clamp(64, 2048) as i32;
    let req_h = opts.height_px.clamp(48, 2048) as i32;

    let mut hints = EncodeHints::default().with(EncodeHintValue::Margin(opts.margin.min(20).to_string()));
    match opts.format {
        CodeGenFormat::QrCode => {
            hints = hints
                .with(EncodeHintValue::ErrorCorrection(
                    opts.error_correction.as_str().to_string(),
                ))
                .with(EncodeHintValue::CharacterSet("UTF-8".to_string()));
        }
        CodeGenFormat::Aztec => {
            let pct = match opts.error_correction {
                QrErrorCorrection::L => "25",
                QrErrorCorrection::M => "33",
                QrErrorCorrection::Q => "45",
                QrErrorCorrection::H => "60",
            };
            hints = hints.with(EncodeHintValue::ErrorCorrection(pct.to_string()));
        }
        CodeGenFormat::Pdf417 => {
            let lvl = match opts.error_correction {
                QrErrorCorrection::L => "1",
                QrErrorCorrection::M => "2",
                QrErrorCorrection::Q => "4",
                QrErrorCorrection::H => "6",
            };
            hints = hints.with(EncodeHintValue::ErrorCorrection(lvl.to_string()));
        }
        _ => {}
    }

    let writer = MultiFormatWriter::default();
    let matrix = writer
        .encode_with_hints(payload, &opts.format.rxing_format(), req_w, req_h, &hints)
        .map_err(|e| format!("{:?} encode error: {e}", opts.format))?;

    let w = matrix.getWidth().max(1);
    let h = matrix.getHeight().max(1);
    let fg = opts.fg_rgba;
    let bg = if opts.transparent_bg {
        [0, 0, 0, 0]
    } else {
        opts.bg_rgba
    };

    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    let mut path_d = String::new();
    // Run-length horizontal runs per row so vector SVG is crisp & compact.
    for y in 0..h {
        let mut x = 0u32;
        while x < w {
            let is_dark = matrix.get(x, y);
            let run_start = x;
            while x < w && matrix.get(x, y) == is_dark {
                x += 1;
            }
            let run_len = x - run_start;
            let col = if is_dark { fg } else { bg };
            for _ in 0..run_len {
                rgba.extend_from_slice(&col);
            }
            if is_dark {
                path_d.push_str(&format!("M{run_start} {y}h{run_len}v1h-{run_len}z"));
            }
        }
    }

    let mut png_bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png_bytes)
        .write_image(&rgba, w, h, image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG encode failed: {e}"))?;

    let fg_hex = format!("#{:02X}{:02X}{:02X}", fg[0], fg[1], fg[2]);
    let bg_rect = if opts.transparent_bg {
        String::new()
    } else {
        format!(
            "<rect width=\"{w}\" height=\"{h}\" fill=\"#{:02X}{:02X}{:02X}\"/>",
            bg[0], bg[1], bg[2]
        )
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" shape-rendering=\"crispEdges\">{bg_rect}<path d=\"{path_d}\" fill=\"{fg_hex}\"/></svg>"
    );

    Ok(GeneratedCode {
        width: w,
        height: h,
        rgba,
        png_bytes,
        svg,
    })
}
