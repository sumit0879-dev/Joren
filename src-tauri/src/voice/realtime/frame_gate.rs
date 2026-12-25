//! frame_gate.rs — Change-gated adaptive <=1fps JPEG screen-frame pump for Live S2S.
//!
//! Downscales candidate screenshots to 64x36 grayscale to compute mean/pixel diff
//! against the previous transmitted frame. Skips unchanged frames, enforces adaptive
//! intervals (1000ms busy, 3000ms idle, 60s keepalive), and encodes JPEG at <=1280px q=78.

use crate::voice::errors::VoiceError;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, RgbaImage};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const THUMB_WIDTH: u32 = 64;
pub const THUMB_HEIGHT: u32 = 36;
pub const DEFAULT_DIFF_THRESHOLD: f32 = 0.012;
pub const DEFAULT_PIXEL_DELTA: u8 = 12;
pub const DEFAULT_MIN_CHANGED_RATIO: f32 = 0.02;
pub const DEFAULT_BUSY_INTERVAL_MS: u64 = 1000;
pub const DEFAULT_IDLE_INTERVAL_MS: u64 = 3000;
pub const DEFAULT_KEEPALIVE_INTERVAL_MS: u64 = 60_000;
pub const DEFAULT_MAX_EDGE: u32 = 1280;
pub const DEFAULT_JPEG_QUALITY: u8 = 78;

/// Bounding box in original image coordinates representing changed pixels between two frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffBbox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Adaptive change-gated screen frame gate enforcing <=1fps multimodal bandwidth budgets.
pub struct FrameGate {
    prev_thumb: Option<Vec<u8>>,
    last_sent_at: Option<Instant>,
    diff_threshold: f32,
    pixel_delta: u8,
    min_changed_ratio: f32,
    busy_interval: Duration,
    idle_interval: Duration,
    keepalive_interval: Duration,
    frames_sent: Arc<AtomicU64>,
    frames_skipped: Arc<AtomicU64>,
}

impl Default for FrameGate {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameGate {
    pub fn new() -> Self {
        Self {
            prev_thumb: None,
            last_sent_at: None,
            diff_threshold: DEFAULT_DIFF_THRESHOLD,
            pixel_delta: DEFAULT_PIXEL_DELTA,
            min_changed_ratio: DEFAULT_MIN_CHANGED_RATIO,
            busy_interval: Duration::from_millis(DEFAULT_BUSY_INTERVAL_MS),
            idle_interval: Duration::from_millis(DEFAULT_IDLE_INTERVAL_MS),
            keepalive_interval: Duration::from_millis(DEFAULT_KEEPALIVE_INTERVAL_MS),
            frames_sent: Arc::new(AtomicU64::new(0)),
            frames_skipped: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn with_intervals(
        mut self,
        busy_interval_ms: u64,
        idle_interval_ms: u64,
        keepalive_interval_ms: u64,
    ) -> Self {
        self.busy_interval = Duration::from_millis(busy_interval_ms);
        self.idle_interval = Duration::from_millis(idle_interval_ms);
        self.keepalive_interval = Duration::from_millis(keepalive_interval_ms);
        self
    }

    pub fn with_diff_threshold(mut self, diff_threshold: f32) -> Self {
        self.diff_threshold = diff_threshold.clamp(0.0, 1.0);
        self
    }

    /// Evaluates whether `img` should be transmitted now based on elapsed interval,
    /// keepalive timer, and 64x36 grayscale diff against the last sent frame.
    pub fn should_send(&mut self, img: &DynamicImage, is_busy: bool) -> bool {
        let now = Instant::now();
        let min_interval = if is_busy {
            self.busy_interval
        } else {
            self.idle_interval
        };

        if let Some(last) = self.last_sent_at {
            if now.saturating_duration_since(last) < min_interval {
                self.frames_skipped.fetch_add(1, Ordering::Relaxed);
                return false;
            }
        }

        let thumb = thumbnail_gray(img);

        let should = match (&self.prev_thumb, self.last_sent_at) {
            (None, _) => true,
            (_, Some(last)) if now.saturating_duration_since(last) >= self.keepalive_interval => {
                true
            }
            (Some(prev), _) => {
                let (mean_diff, changed_ratio) =
                    compare_thumbnails(prev, &thumb, self.pixel_delta);
                mean_diff >= self.diff_threshold || changed_ratio >= self.min_changed_ratio
            }
        };

        if should {
            self.prev_thumb = Some(thumb);
            self.last_sent_at = Some(now);
            self.frames_sent.fetch_add(1, Ordering::Relaxed);
            true
        } else {
            self.frames_skipped.fetch_add(1, Ordering::Relaxed);
            false
        }
    }

    pub fn frames_sent(&self) -> u64 {
        self.frames_sent.load(Ordering::Relaxed)
    }

    pub fn frames_skipped(&self) -> u64 {
        self.frames_skipped.load(Ordering::Relaxed)
    }

    pub fn counters(&self) -> (Arc<AtomicU64>, Arc<AtomicU64>) {
        (Arc::clone(&self.frames_sent), Arc::clone(&self.frames_skipped))
    }

    pub fn reset(&mut self) {
        self.prev_thumb = None;
        self.last_sent_at = None;
    }

    /// Resizes `img` so its longest edge is at most `max_edge` and encodes as RGB8 JPEG.
    pub fn encode_jpeg(img: &DynamicImage, max_edge: u32, quality: u8) -> Result<Vec<u8>, VoiceError> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Err(VoiceError::Internal("Cannot encode empty image".to_string()));
        }

        let resized = if max_edge > 0 && w.max(h) > max_edge {
            img.resize(max_edge, max_edge, FilterType::Triangle)
        } else {
            img.clone()
        };

        let rgb = DynamicImage::ImageRgb8(resized.to_rgb8());
        let mut out = Vec::with_capacity(64 * 1024);
        let mut encoder = JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
        encoder
            .encode_image(&rgb)
            .map_err(|e| VoiceError::Internal(format!("JPEG encode failed: {}", e)))?;
        Ok(out)
    }

    /// Computes a bounding box in `curr`'s coordinate space covering regions that changed
    /// relative to `prev`, using 64x36 grayscale comparison. Returns `None` if unchanged.
    pub fn diff_bbox(prev: &DynamicImage, curr: &DynamicImage, pixel_threshold: u8) -> Option<DiffBbox> {
        let t_prev = thumbnail_gray(prev);
        let t_curr = thumbnail_gray(curr);
        let (cw, ch) = curr.dimensions();
        if cw == 0 || ch == 0 {
            return None;
        }

        let mut min_x = THUMB_WIDTH;
        let mut min_y = THUMB_HEIGHT;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let mut found = false;

        for y in 0..THUMB_HEIGHT {
            for x in 0..THUMB_WIDTH {
                let idx = (y * THUMB_WIDTH + x) as usize;
                let diff = t_prev[idx].abs_diff(t_curr[idx]);
                if diff > pixel_threshold {
                    found = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }

        if !found {
            return None;
        }

        // Expand by 1 thumbnail cell for safety margin
        let px0 = min_x.saturating_sub(1);
        let py0 = min_y.saturating_sub(1);
        let px1 = (max_x + 2).min(THUMB_WIDTH);
        let py1 = (max_y + 2).min(THUMB_HEIGHT);

        let x = ((px0 as f32 / THUMB_WIDTH as f32) * cw as f32).floor() as u32;
        let y = ((py0 as f32 / THUMB_HEIGHT as f32) * ch as f32).floor() as u32;
        let x2 = ((px1 as f32 / THUMB_WIDTH as f32) * cw as f32).ceil() as u32;
        let y2 = ((py1 as f32 / THUMB_HEIGHT as f32) * ch as f32).ceil() as u32;

        Some(DiffBbox {
            x: x.min(cw.saturating_sub(1)),
            y: y.min(ch.saturating_sub(1)),
            width: x2.min(cw).saturating_sub(x).max(1),
            height: y2.min(ch).saturating_sub(y).max(1),
        })
    }
}

/// Captures the primary display as a `DynamicImage`.
pub fn capture_primary_screen() -> Result<DynamicImage, VoiceError> {
    let screens = screenshots::Screen::all()
        .map_err(|e| VoiceError::Internal(format!("Failed to enumerate screens: {}", e)))?;
    let primary = screens
        .into_iter()
        .next()
        .ok_or_else(|| VoiceError::Internal("No primary screen found".to_string()))?;

    let captured = primary
        .capture()
        .map_err(|e| VoiceError::Internal(format!("Screen capture failed: {}", e)))?;

    let w = captured.width();
    let h = captured.height();
    let rgba = RgbaImage::from_raw(w, h, captured.into_raw())
        .ok_or_else(|| VoiceError::Internal("Failed to construct RgbaImage from capture".to_string()))?;
    Ok(DynamicImage::ImageRgba8(rgba))
}

fn thumbnail_gray(img: &DynamicImage) -> Vec<u8> {
    img.resize_exact(THUMB_WIDTH, THUMB_HEIGHT, FilterType::Nearest)
        .to_luma8()
        .into_raw()
}

fn compare_thumbnails(prev: &[u8], curr: &[u8], pixel_delta: u8) -> (f32, f32) {
    let len = prev.len().min(curr.len());
    if len == 0 {
        return (1.0, 1.0);
    }

    let mut sum_diff: u64 = 0;
    let mut changed: u64 = 0;

    for i in 0..len {
        let d = prev[i].abs_diff(curr[i]);
        sum_diff += d as u64;
        if d > pixel_delta {
            changed += 1;
        }
    }

    let mean_diff = (sum_diff as f32) / (len as f32 * 255.0);
    let changed_ratio = (changed as f32) / (len as f32);
    (mean_diff, changed_ratio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn solid_img(w: u32, h: u32, color: [u8; 3]) -> DynamicImage {
        let img = RgbImage::from_pixel(w, h, Rgb(color));
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn test_frame_gate_first_sent_then_unchanged_skipped() {
        let mut gate = FrameGate::new().with_intervals(0, 0, 60_000);
        let a = solid_img(320, 180, [40, 40, 40]);

        assert!(gate.should_send(&a, true));
        assert!(!gate.should_send(&a, true));
        assert_eq!(gate.frames_sent(), 1);
        assert_eq!(gate.frames_skipped(), 1);
    }

    #[test]
    fn test_frame_gate_rate_limit_and_change_detection() {
        let mut gate = FrameGate::new().with_intervals(80, 200, 60_000);
        let dark = solid_img(320, 180, [10, 10, 10]);
        let bright = solid_img(320, 180, [240, 240, 240]);

        assert!(gate.should_send(&dark, true));
        // Immediately changed frame must still be rate-limited
        assert!(!gate.should_send(&bright, true));

        std::thread::sleep(Duration::from_millis(95));
        assert!(gate.should_send(&bright, true));
        assert_eq!(gate.frames_sent(), 2);
        assert_eq!(gate.frames_skipped(), 1);
    }

    #[test]
    fn test_frame_gate_keepalive() {
        let mut gate = FrameGate::new().with_intervals(0, 0, 50);
        let a = solid_img(160, 90, [100, 100, 100]);

        assert!(gate.should_send(&a, false));
        assert!(!gate.should_send(&a, false));

        std::thread::sleep(Duration::from_millis(65));
        assert!(gate.should_send(&a, false));
        assert_eq!(gate.frames_sent(), 2);
    }

    #[test]
    fn test_encode_jpeg_resizes_and_produces_valid_jpeg() {
        let large = solid_img(2560, 1440, [60, 120, 200]);
        let jpeg = FrameGate::encode_jpeg(&large, 1280, 78).unwrap();
        assert!(jpeg.len() > 100);
        assert_eq!(&jpeg[0..2], &[0xFF, 0xD8]); // JPEG SOI

        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert!(decoded.width() <= 1280);
        assert!(decoded.height() <= 1280);
    }

    #[test]
    fn test_diff_bbox_localizes_region() {
        let prev = solid_img(640, 360, [20, 20, 20]);
        let mut curr_rgb = RgbImage::from_pixel(640, 360, Rgb([20, 20, 20]));
        for y in 180..260 {
            for x in 320..480 {
                curr_rgb.put_pixel(x, y, Rgb([250, 250, 250]));
            }
        }
        let curr = DynamicImage::ImageRgb8(curr_rgb);

        assert!(FrameGate::diff_bbox(&prev, &prev, 12).is_none());
        let bbox = FrameGate::diff_bbox(&prev, &curr, 12).expect("expected diff bbox");
        assert!(bbox.x >= 280 && bbox.x <= 340);
        assert!(bbox.y >= 150 && bbox.y <= 200);
        assert!(bbox.width > 120 && bbox.height > 60);
    }
}
