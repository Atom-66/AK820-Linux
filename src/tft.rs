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

use image::codecs::gif::{GifDecoder, GifEncoder, Repeat};
use image::{AnimationDecoder, Delay, Frame as GifFrame, ImageReader, RgbaImage};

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

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x1e, 0x11, 0x11, 0x1e, 0x11, 0x11, 0x1e],
        'C' => [0x0e, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0e],
        'D' => [0x1e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1e],
        'E' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x1f],
        'F' => [0x1f, 0x10, 0x10, 0x1e, 0x10, 0x10, 0x10],
        'G' => [0x0e, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0e],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x1f],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0c],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x1e, 0x11, 0x11, 0x1e, 0x10, 0x10, 0x10],
        'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0d],
        'R' => [0x1e, 0x11, 0x11, 0x1e, 0x14, 0x12, 0x11],
        'S' => [0x0f, 0x10, 0x10, 0x0e, 0x01, 0x01, 0x1e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0a, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1f],
        '0' => [0x0e, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0e],
        '1' => [0x04, 0x0c, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1f],
        '3' => [0x1e, 0x01, 0x01, 0x0e, 0x01, 0x01, 0x1e],
        '4' => [0x02, 0x06, 0x0a, 0x12, 0x1f, 0x02, 0x02],
        '5' => [0x1f, 0x10, 0x1e, 0x01, 0x01, 0x11, 0x0e],
        '6' => [0x06, 0x08, 0x10, 0x1e, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x0f, 0x01, 0x02, 0x0c],
        ' ' => [0; 7],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        '?' => [0x0e, 0x11, 0x01, 0x02, 0x04, 0x00, 0x04],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x0c, 0x04, 0x08],
        ':' => [0x00, 0x0c, 0x0c, 0x00, 0x0c, 0x0c, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1f, 0x00, 0x00, 0x00],
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1f],
        '+' => [0x00, 0x04, 0x04, 0x1f, 0x04, 0x04, 0x00],
        '=' => [0x00, 0x00, 0x1f, 0x00, 0x1f, 0x00, 0x00],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '*' => [0x00, 0x04, 0x15, 0x0e, 0x15, 0x04, 0x00],
        '#' => [0x0a, 0x0a, 0x1f, 0x0a, 0x1f, 0x0a, 0x0a],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        _ => [0x1f, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1f],
    }
}

/// One editable 128×128 frame with its playback delay.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorFrame {
    pub rgba: Vec<u8>,
    pub delay_ms: u32,
}

impl EditorFrame {
    pub fn blank(delay_ms: u32) -> Self {
        Self {
            rgba: [0u8, 0, 0, 255].repeat(TFT_SIZE * TFT_SIZE),
            delay_ms: delay_ms.clamp(20, 4000),
        }
    }

    pub fn from_processed(frame: &ProcessedFrame) -> Self {
        Self {
            rgba: frame.rgba.clone(),
            delay_ms: frame.delay_ms.clamp(20, 4000),
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let offset = (y * TFT_SIZE + x) * 4;
        [
            self.rgba[offset],
            self.rgba[offset + 1],
            self.rgba[offset + 2],
            self.rgba[offset + 3],
        ]
    }
}

/// Editable TFT animation: ordered frames, selection, undo snapshots and
/// raster editing operations (brush, fill, text, GIF export, upload blob).
#[derive(Debug, Clone, PartialEq)]
pub struct TftDocument {
    pub frames: Vec<EditorFrame>,
    pub selected: usize,
    undo: Vec<Vec<EditorFrame>>,
    redo: Vec<Vec<EditorFrame>>,
}

impl Default for TftDocument {
    fn default() -> Self {
        Self::blank_document()
    }
}

impl TftDocument {
    pub fn blank_document() -> Self {
        Self {
            frames: vec![EditorFrame::blank(100)],
            selected: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn from_processed(processed: Vec<ProcessedFrame>) -> Self {
        let frames: Vec<EditorFrame> = processed
            .iter()
            .filter(|frame| frame.rgba.len() == TFT_SIZE * TFT_SIZE * 4)
            .map(EditorFrame::from_processed)
            .collect();
        if frames.is_empty() {
            return Self::blank_document();
        }
        Self {
            frames,
            selected: 0,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn from_raw(raw: &[RawFrame], options: TftOptions) -> Self {
        Self::from_processed(process_animation(raw, options))
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    pub fn current(&self) -> &EditorFrame {
        let index = self.selected.min(self.frames.len().saturating_sub(1));
        &self.frames[index]
    }

    pub fn current_mut(&mut self) -> &mut EditorFrame {
        let index = self.selected.min(self.frames.len().saturating_sub(1));
        &mut self.frames[index]
    }

    pub fn clamp_selected(&mut self) {
        if self.frames.is_empty() {
            self.frames.push(EditorFrame::blank(100));
        }
        self.selected = self.selected.min(self.frames.len() - 1);
    }

    pub fn push_undo(&mut self) {
        self.undo.push(self.frames.clone());
        if self.undo.len() > 64 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(self.frames.clone());
            if self.redo.len() > 64 {
                self.redo.remove(0);
            }
            self.frames = previous;
            self.clamp_selected();
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.frames.clone());
            if self.undo.len() > 64 {
                self.undo.remove(0);
            }
            self.frames = next;
            self.clamp_selected();
            true
        } else {
            false
        }
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Moves the selected frame one position left/right (`delta` = -1/+1).
    pub fn shift_frame(&mut self, delta: i32) -> bool {
        let from = self.selected.min(self.frames.len().saturating_sub(1));
        let to = from as i32 + delta;
        if to < 0 || to >= self.frames.len() as i32 {
            return false;
        }
        self.move_frame(from, to as usize)
    }

    /// Reorders frames (timeline drag/reorder) preserving selection on the
    /// moved frame.
    pub fn move_frame(&mut self, from: usize, to: usize) -> bool {
        if self.frames.len() < 2
            || from >= self.frames.len()
            || to >= self.frames.len()
            || from == to
        {
            return false;
        }
        self.push_undo();
        let frame = self.frames.remove(from);
        self.frames.insert(to, frame);
        self.selected = to;
        true
    }

    /// Sets the delay of every frame at once.
    pub fn set_all_delays(&mut self, delay_ms: u32) {
        if self.frames.is_empty() {
            return;
        }
        let delay = delay_ms.clamp(20, 4000);
        if self.frames.iter().all(|frame| frame.delay_ms == delay) {
            return;
        }
        self.push_undo();
        for frame in &mut self.frames {
            frame.delay_ms = delay;
        }
    }

    /// Flood-fills the contiguous same-colour region at `(x, y)` (paint bucket).
    pub fn flood_fill(&mut self, x: i32, y: i32, color: [u8; 4]) -> bool {
        if x < 0 || y < 0 || x >= TFT_SIZE as i32 || y >= TFT_SIZE as i32 {
            return false;
        }
        let target = self.current().pixel(x as usize, y as usize);
        if target == color {
            return false;
        }
        self.push_undo();
        let (w, h) = (TFT_SIZE as i32, TFT_SIZE as i32);
        let mut stack = vec![(x, y)];
        let mut rgba = self.current().rgba.clone();
        while let Some((px, py)) = stack.pop() {
            if px < 0 || py < 0 || px >= w || py >= h {
                continue;
            }
            let offset = (py as usize * TFT_SIZE + px as usize) * 4;
            if rgba[offset..offset + 4] != target {
                continue;
            }
            rgba[offset..offset + 4].copy_from_slice(&color);
            stack.push((px + 1, py));
            stack.push((px - 1, py));
            stack.push((px, py + 1));
            stack.push((px, py - 1));
        }
        self.current_mut().rgba = rgba;
        true
    }

    pub fn reset_blank(&mut self) {
        self.push_undo();
        self.frames = vec![EditorFrame::blank(100)];
        self.selected = 0;
    }

    pub fn add_frame(&mut self) {
        self.push_undo();
        let delay = self.current().delay_ms;
        let insert = (self.selected + 1).min(self.frames.len());
        self.frames.insert(insert, EditorFrame::blank(delay));
        self.selected = insert;
    }

    pub fn duplicate_frame(&mut self) {
        if self.frames.is_empty() {
            self.reset_blank();
            return;
        }
        self.push_undo();
        let copy = self.current().clone();
        let insert = (self.selected + 1).min(self.frames.len());
        self.frames.insert(insert, copy);
        self.selected = insert;
    }

    pub fn delete_frame(&mut self) -> bool {
        if self.frames.len() <= 1 {
            return false;
        }
        self.push_undo();
        self.frames.remove(self.selected);
        self.clamp_selected();
        true
    }

    pub fn set_delay(&mut self, delay_ms: u32) {
        if self.frames.is_empty() {
            return;
        }
        self.push_undo();
        let index = self.selected.min(self.frames.len() - 1);
        self.frames[index].delay_ms = delay_ms.clamp(20, 4000);
    }

    pub fn fill_selected(&mut self, color: [u8; 4]) {
        self.push_undo();
        let frame = self.current_mut();
        for pixel in frame.rgba.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&color);
        }
    }

    pub fn clear_selected(&mut self) {
        self.fill_selected([0, 0, 0, 255]);
    }

    pub fn paint_pixel_raw(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if self.frames.is_empty() {
            self.frames.push(EditorFrame::blank(100));
        }
        if x < 0 || y < 0 || x >= TFT_SIZE as i32 || y >= TFT_SIZE as i32 {
            return;
        }
        let offset = (y as usize * TFT_SIZE + x as usize) * 4;
        let frame = self.current_mut();
        frame.rgba[offset..offset + 4].copy_from_slice(&color);
    }

    pub fn paint_brush_raw(&mut self, cx: i32, cy: i32, radius: u32, color: [u8; 4]) {
        let r = radius as i32;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    self.paint_pixel_raw(cx + dx, cy + dy, color);
                }
            }
        }
    }

    /// Rasterises text using a built-in 5×7 pixel font (lowercase is mapped to
    /// uppercase) at `(x, y)` with an integer scale of `size` (1..=8).
    pub fn draw_text(&mut self, text: &str, x: i32, y: i32, size: u32, color: [u8; 4]) -> bool {
        if text.is_empty() {
            return false;
        }
        self.push_undo();
        let scale = size.clamp(1, 8) as i32;
        let mut cursor_x = x;
        for ch in text.chars() {
            let glyph = glyph_5x7(ch);
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) != 0 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let px = cursor_x + col * scale + sx;
                                let py = y + row as i32 * scale + sy;
                                self.paint_pixel_raw(px, py, color);
                            }
                        }
                    }
                }
            }
            cursor_x += 6 * scale;
        }
        true
    }

    /// Wraps the editable frames into the 128×128 upload blob layout.
    pub fn build_upload_blob(&self) -> Result<Vec<u8>, String> {
        let processed: Vec<ProcessedFrame> = self
            .frames
            .iter()
            .map(|frame| ProcessedFrame {
                rgba: frame.rgba.clone(),
                delay_ms: frame.delay_ms,
            })
            .collect();
        build_blob(&processed)
    }

    /// Writes the animation as an infinite-looping GIF (128×128, per-frame
    /// delays preserved).
    pub fn export_gif(&self, path: &Path) -> Result<(), String> {
        if self.frames.is_empty() {
            return Err("Brak klatek do eksportu GIF.".to_owned());
        }
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|err| format!("Nie można utworzyć {}: {err}", parent.display()))?;
            }
        }
        let file = File::create(path)
            .map_err(|err| format!("Nie można utworzyć {}: {err}", path.display()))?;
        let mut encoder = GifEncoder::new(file);
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|err| format!("Błąd GIF: {err}"))?;
        for frame in &self.frames {
            let image = RgbaImage::from_raw(TFT_SIZE as u32, TFT_SIZE as u32, frame.rgba.clone())
                .ok_or_else(|| "Nieprawidłowy rozmiar klatki TFT.".to_owned())?;
            let gif_frame = GifFrame::from_parts(
                image,
                0,
                0,
                Delay::from_numer_denom_ms(frame.delay_ms.max(20), 1),
            );
            encoder
                .encode_frame(gif_frame)
                .map_err(|err| format!("Błąd zapisu klatki GIF: {err}"))?;
        }
        Ok(())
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

    #[test]
    fn editor_brush_text_and_undo_modify_frames() {
        let mut doc = TftDocument::blank_document();
        assert_eq!(doc.frame_count(), 1);
        assert_eq!(doc.current().pixel(0, 0), [0, 0, 0, 255]);
        doc.push_undo();
        doc.paint_brush_raw(10, 12, 2, [255, 0, 0, 255]);
        assert_eq!(doc.current().pixel(10, 12), [255, 0, 0, 255]);
        assert_eq!(doc.current().pixel(12, 12), [255, 0, 0, 255]);
        assert_eq!(doc.current().pixel(13, 12), [0, 0, 0, 255]);
        assert!(doc.undo());
        assert_eq!(doc.current().pixel(10, 12), [0, 0, 0, 255]);

        assert!(doc.draw_text("AB", 4, 4, 2, [0, 255, 0, 255]));
        assert!(doc
            .current()
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel == &[0, 255, 0, 255]));
        let after_text = doc.current().clone();
        assert!(doc.undo());
        assert_ne!(doc.current(), &after_text);
        assert!(!doc.can_undo());
    }

    #[test]
    fn editor_frame_operations_and_upload_blob() {
        let mut doc = TftDocument::blank_document();
        doc.fill_selected([255, 0, 0, 255]);
        doc.add_frame();
        assert_eq!(doc.frame_count(), 2);
        assert_eq!(doc.selected, 1);
        doc.fill_selected([0, 0, 255, 255]);
        doc.set_delay(200);
        assert_eq!(doc.current().delay_ms, 200);
        doc.duplicate_frame();
        assert_eq!(doc.frame_count(), 3);
        assert!(doc.delete_frame());
        assert_eq!(doc.frame_count(), 2);
        let blob = doc.build_upload_blob().unwrap();
        assert_eq!(blob[0], 2);
        assert_eq!(blob[1], 50); // first frame 100 ms -> 50
        assert_eq!(blob[2], 100); // second frame 200 ms -> 100
        assert_eq!(blob.len() % 4096, 0);
    }

    #[test]
    fn redo_bucket_fill_frame_reorder_and_all_delays() {
        let mut doc = TftDocument::blank_document();
        doc.flood_fill(10, 10, [12, 34, 56, 255]);
        assert_eq!(doc.current().pixel(0, 0), [12, 34, 56, 255]);
        assert_eq!(doc.current().pixel(127, 127), [12, 34, 56, 255]);
        assert!(doc.undo());
        assert_eq!(doc.current().pixel(0, 0), [0, 0, 0, 255]);
        assert!(doc.can_redo());
        assert!(doc.redo());
        assert_eq!(doc.current().pixel(0, 0), [12, 34, 56, 255]);
        assert!(!doc.can_redo());

        doc.add_frame();
        doc.fill_selected([9, 9, 9, 255]);
        doc.set_all_delays(250);
        assert!(doc.frames.iter().all(|frame| frame.delay_ms == 250));
        assert!(doc.shift_frame(-1));
        assert_eq!(doc.selected, 0);
        assert_eq!(doc.frames[0].pixel(0, 0), [9, 9, 9, 255]);
        assert!(doc.move_frame(0, 1));
        assert_eq!(doc.frames[1].pixel(0, 0), [9, 9, 9, 255]);
    }

    #[test]
    fn editor_gif_export_roundtrips_through_loader() {
        let mut doc = TftDocument::blank_document();
        doc.fill_selected([255, 0, 0, 255]);
        doc.set_delay(150);
        doc.add_frame();
        doc.fill_selected([0, 255, 0, 255]);
        doc.set_delay(250);
        let dir = std::env::temp_dir().join(format!("ak820-tft-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("animation.gif");
        doc.export_gif(&path).unwrap();
        let loaded = load_animation(&path).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].width, 128);
        assert_eq!(loaded[0].height, 128);
        assert_eq!(loaded[0].delay_ms, 150);
        assert_eq!(loaded[1].delay_ms, 250);
        assert_eq!(&loaded[0].rgba[..3], &[255, 0, 0]);
        assert_eq!(&loaded[1].rgba[..3], &[0, 255, 0]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
