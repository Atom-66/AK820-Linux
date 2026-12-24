//! TFT image / GIF decoding, preview transformation and RGB565 upload blob
//! assembly following `PROTOCOL.md` §5.
//!
//! The upload button in the GUI stays disabled until the screen transfer is
//! verified on hardware; this module nevertheless implements the full data
//! model and byte layout so the preview, frame limits and estimated size match
//! the protocol specification.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, ImageReader};

pub const TFT_SIZE: usize = 128;
pub const TFT_HEADER_LEN: usize = 256;
pub const TFT_FRAME_BYTES: usize = TFT_SIZE * TFT_SIZE * 2;
pub const TFT_MAX_FRAMES: usize = 140;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FitMode {
    Fit,
    Crop,
    Stretch,
}

impl FitMode {
    pub const ALL: [FitMode; 3] = [FitMode::Fit, FitMode::Crop, FitMode::Stretch];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fit => "Dopasuj (Fit)",
            Self::Crop => "Wypełnij i przytnij (Crop)",
            Self::Stretch => "Rozciągnij (Stretch)",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawFrame {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub delay_ms: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessedFrame {
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TftOptions {
    pub fit: FitMode,
    /// `-100..=100`.
    pub brightness: i32,
    /// `-100..=100`.
    pub contrast: i32,
    /// Playback speed multiplier `0.25..=4.0`.
    pub speed: f32,
    /// Maximum number of frames included in the upload blob (`1..=140`).
    pub frame_limit: usize,
}

impl Default for TftOptions {
    fn default() -> Self {
        Self {
            fit: FitMode::Fit,
            brightness: 0,
            contrast: 0,
            speed: 1.0,
            frame_limit: TFT_MAX_FRAMES,
        }
    }
}

impl TftOptions {
    pub fn clamped(mut self) -> Self {
        self.brightness = self.brightness.clamp(-100, 100);
        self.contrast = self.contrast.clamp(-100, 100);
        if !self.speed.is_finite() {
            self.speed = 1.0;
        }
        self.speed = self.speed.clamp(0.25, 4.0);
        self.frame_limit = self.frame_limit.clamp(1, TFT_MAX_FRAMES);
        self
    }
}

/// Decodes a static image or animated GIF into RGBA frames (up to 140).
pub fn load_animation(path: &Path) -> Result<Vec<RawFrame>, String> {
    if !path.is_file() {
        return Err(format!("Nie znaleziono pliku: {}", path.display()));
    }
    let is_gif = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("gif"))
        .unwrap_or(false);
    if is_gif {
        let file = File::open(path).map_err(|err| format!("Nie można otworzyć pliku: {err}"))?;
        let decoder = GifDecoder::new(BufReader::new(file))
            .map_err(|err| format!("Nie można odczytać GIF-a: {err}"))?;
        let mut frames = Vec::new();
        for frame in decoder.into_frames().take(TFT_MAX_FRAMES) {
            let frame = frame.map_err(|err| format!("Błąd dekodowania klatki GIF: {err}"))?;
            let (num, den) = frame.delay().numer_denom_ms();
            let delay_ms = num.checked_div(den).map(|v| v.max(20)).unwrap_or(100);
            let buffer = frame.into_buffer();
            let (width, height) = buffer.dimensions();
            frames.push(RawFrame {
                rgba: buffer.into_raw(),
                width,
                height,
                delay_ms,
            });
        }
        if frames.is_empty() {
            return Err("GIF nie zawiera żadnych klatek.".to_owned());
        }
        Ok(frames)
    } else {
        let decoded = ImageReader::open(path)
            .map_err(|err| format!("Nie można otworzyć pliku: {err}"))?
            .with_guessed_format()
            .map_err(|err| format!("Nie można rozpoznać formatu: {err}"))?
            .decode()
            .map_err(|err| format!("Nie można zdekodować obrazu: {err}"))?;
        let rgba = decoded.to_rgba8();
        let (width, height) = rgba.dimensions();
        if width == 0 || height == 0 {
            return Err("Obraz ma zerowy rozmiar.".to_owned());
        }
        Ok(vec![RawFrame {
            rgba: rgba.into_raw(),
            width,
            height,
            delay_ms: 100,
        }])
    }
}

fn resize_rgba(rgba: &[u8], width: u32, height: u32, new_width: u32, new_height: u32) -> Vec<u8> {
    let buffer = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .expect("frame buffer size matches dimensions");
    image::imageops::resize(
        &buffer,
        new_width,
        new_height,
        image::imageops::FilterType::Triangle,
    )
    .into_raw()
}

fn draw_on_canvas(
    resized: &[u8],
    width: u32,
    height: u32,
    offset_x: i64,
    offset_y: i64,
) -> Vec<u8> {
    let mut canvas = vec![0u8; TFT_SIZE * TFT_SIZE * 4];
    for y in 0..TFT_SIZE as i64 {
        for x in 0..TFT_SIZE as i64 {
            let src_x = x - offset_x;
            let src_y = y - offset_y;
            if src_x < 0 || src_y < 0 || src_x >= width as i64 || src_y >= height as i64 {
                continue;
            }
            let src = ((src_y as usize) * width as usize + src_x as usize) * 4;
            let dst = ((y as usize) * TFT_SIZE + x as usize) * 4;
            canvas[dst..dst + 4].copy_from_slice(&resized[src..src + 4]);
        }
    }
    canvas
}

fn transform_frame(frame: &RawFrame, options: TftOptions) -> ProcessedFrame {
    let options = options.clamped();
    let (width, height) = (frame.width.max(1), frame.height.max(1));
    let resized = match options.fit {
        FitMode::Fit => {
            let scale =
                ((TFT_SIZE as f32 / width as f32).min(TFT_SIZE as f32 / height as f32)).max(0.001);
            let new_width = ((width as f32 * scale).round() as u32).clamp(1, TFT_SIZE as u32);
            let new_height = ((height as f32 * scale).round() as u32).clamp(1, TFT_SIZE as u32);
            let resized = resize_rgba(&frame.rgba, width, height, new_width, new_height);
            let offset_x = ((TFT_SIZE as u32 - new_width) / 2) as i64;
            let offset_y = ((TFT_SIZE as u32 - new_height) / 2) as i64;
            draw_on_canvas(&resized, new_width, new_height, offset_x, offset_y)
        }
        FitMode::Crop => {
            let scale = (TFT_SIZE as f32 / width as f32)
                .max(TFT_SIZE as f32 / height as f32)
                .max(0.001);
            let new_width = ((width as f32 * scale).round() as u32).max(TFT_SIZE as u32);
            let new_height = ((height as f32 * scale).round() as u32).max(TFT_SIZE as u32);
            let resized = resize_rgba(&frame.rgba, width, height, new_width, new_height);
            let offset_x = -(((new_width - TFT_SIZE as u32) / 2) as i64);
            let offset_y = -(((new_height - TFT_SIZE as u32) / 2) as i64);
            draw_on_canvas(&resized, new_width, new_height, offset_x, offset_y)
        }
        FitMode::Stretch => {
            resize_rgba(&frame.rgba, width, height, TFT_SIZE as u32, TFT_SIZE as u32)
        }
    };

    let brightness = options.brightness as f32 / 100.0 * 127.5;
    let contrast = options.contrast as f32 / 100.0 * 128.0;
    let factor = (259.0 * (contrast + 255.0)) / (255.0 * (259.0 - contrast));
    let mut rgba = resized;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as f32 / 255.0;
        for channel in &mut pixel[..3] {
            // Composite on black (opaque TFT background) then brightness/contrast.
            let value = *channel as f32 * alpha;
            let adjusted = factor * (value - 128.0) + 128.0 + brightness;
            *channel = adjusted.round().clamp(0.0, 255.0) as u8;
        }
        pixel[3] = 255;
    }
    let delay_ms = ((frame.delay_ms as f32 / options.speed).round() as u32).max(20);
    ProcessedFrame { rgba, delay_ms }
}

/// Applies fit/crop/stretch, brightness/contrast, playback speed and frame
/// limit to the decoded frames.
pub fn process_animation(frames: &[RawFrame], options: TftOptions) -> Vec<ProcessedFrame> {
    let options = options.clamped();
    frames
        .iter()
        .take(options.frame_limit)
        .map(|frame| transform_frame(frame, options))
        .collect()
}

/// Converts one RGB888 pixel to little-endian RGB565.
pub fn rgb565(r: u8, g: u8, b: u8) -> [u8; 2] {
    let value = (((r as u16) & 0xF8) << 8) | (((g as u16) & 0xFC) << 3) | ((b as u16) >> 3);
    value.to_le_bytes()
}

/// Total upload blob size padded with `0xFF` to a 4096-byte multiple.
pub fn blob_size(frame_count: usize) -> usize {
    let raw = TFT_HEADER_LEN + frame_count.min(TFT_MAX_FRAMES) * TFT_FRAME_BYTES;
    raw.div_ceil(4096) * 4096
}

/// Maximum blob size for 140 frames (the vendor `gif_maxframes` limit).
pub fn max_blob_size() -> usize {
    blob_size(TFT_MAX_FRAMES)
}

/// Assembles the upload blob described in `PROTOCOL.md` §5.
pub fn build_blob(frames: &[ProcessedFrame]) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("Brak klatek do wysłania.".to_owned());
    }
    if frames.len() > TFT_MAX_FRAMES {
        return Err(format!(
            "Zbyt wiele klatek: {} (limit {TFT_MAX_FRAMES}).",
            frames.len()
        ));
    }
    let size = blob_size(frames.len());
    let mut blob = vec![0xFFu8; size];
    blob[0] = frames.len() as u8;
    for (index, frame) in frames.iter().enumerate() {
        blob[1 + index] = ((frame.delay_ms / 2).clamp(1, 255)) as u8;
    }
    for (index, frame) in frames.iter().enumerate() {
        let start = TFT_HEADER_LEN + index * TFT_FRAME_BYTES;
        for (pixel_index, pixel) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
            let bytes = rgb565(pixel[0], pixel[1], pixel[2]);
            let offset = start + pixel_index * 2;
            blob[offset] = bytes[0];
            blob[offset + 1] = bytes[1];
        }
    }
    Ok(blob)
}

pub fn format_bytes(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_frame(r: u8, g: u8, b: u8) -> RawFrame {
        RawFrame {
            rgba: [r, g, b, 255].repeat(TFT_SIZE * TFT_SIZE),
            width: TFT_SIZE as u32,
            height: TFT_SIZE as u32,
            delay_ms: 200,
        }
    }

    #[test]
    fn rgb565_encoding_matches_protocol() {
        assert_eq!(rgb565(255, 0, 0), [0x00, 0xF8]);
        assert_eq!(rgb565(0, 255, 0), [0xE0, 0x07]);
        assert_eq!(rgb565(0, 0, 255), [0x1F, 0x00]);
    }

    #[test]
    fn blob_header_delays_and_padding_follow_protocol() {
        let frame = ProcessedFrame {
            rgba: [255, 0, 0, 255].repeat(TFT_SIZE * TFT_SIZE),
            delay_ms: 200,
        };
        let blob = build_blob(std::slice::from_ref(&frame)).unwrap();
        assert_eq!(blob.len(), 36864);
        assert_eq!(blob.len() % 4096, 0);
        assert_eq!(blob[0], 1);
        assert_eq!(blob[1], 100);
        assert!(blob[2..256].iter().all(|&b| b == 0xFF));
        assert_eq!(&blob[256..258], &[0x00, 0xF8]);
        assert_eq!(blob_size(1), 36864);
        assert_eq!(blob_size(TFT_MAX_FRAMES), 4096 * 1121);
        assert_eq!(max_blob_size(), 4_591_616);
        assert!(build_blob(&[]).is_err());
    }

    #[test]
    fn fit_crop_and_stretch_all_produce_128_square_opaque_frames() {
        let wide = RawFrame {
            rgba: [10, 20, 30, 255].repeat(64 * 16),
            width: 64,
            height: 16,
            delay_ms: 50,
        };
        for fit in FitMode::ALL {
            let processed = process_animation(
                std::slice::from_ref(&wide),
                TftOptions {
                    fit,
                    ..Default::default()
                },
            );
            assert_eq!(processed.len(), 1);
            assert_eq!(processed[0].rgba.len(), TFT_SIZE * TFT_SIZE * 4);
            assert!(processed[0]
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255));
        }
    }

    #[test]
    fn frame_limit_speed_and_brightness_are_applied() {
        let frame = ProcessedFrame {
            rgba: [100, 100, 100, 255].repeat(TFT_SIZE * TFT_SIZE),
            delay_ms: 200,
        };
        let blob = build_blob(&[frame.clone(), frame]).unwrap();
        assert_eq!(blob[0], 2);

        let frames = vec![solid_frame(100, 100, 100); 5];
        let processed = process_animation(
            &frames,
            TftOptions {
                frame_limit: 3,
                speed: 2.0,
                brightness: 50,
                ..Default::default()
            },
        );
        assert_eq!(processed.len(), 3);
        assert_eq!(processed[0].delay_ms, 100);
        assert!(processed[0].rgba[0] > 100);
    }
}
