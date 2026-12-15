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
}
