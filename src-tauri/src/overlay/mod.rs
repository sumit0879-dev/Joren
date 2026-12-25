//! overlay/mod.rs — Win32 Click-Through Layered Overlay & Declarative Draw Grammar
//!
//! Renders crisp, anti-aliased visual annotations (boxes, circles, lines, arrows,
//! step pills, labels, voice-pick numbered badges 1..48, and animated Joren pointer)
//! on a topmost, click-through layered Win32 window excluded from screen capture
//! (`WDA_EXCLUDEFROMCAPTURE`).
//!
//! Grammar (adapted from MIT-licensed freefall / opensky specs):
//! - `box x y w h [color=#6E7BFF] [@id] [label="..."]`
//! - `circle cx cy r [color=...] [@id]`
//! - `line x1 y1 x2 y2 [color=...] [@id]`
//! - `arrow x1 y1 x2 y2 [color=...] [@id]`
//! - `step k x y "text" [color=...] [@id]`
//! - `label x y "text" [color=...] [@id]`
//! - `number n x y [label="..."]`
//! - `pointer x y [tap]`
//! - `erase @id`
//! - `clear`

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

static OVERLAY_GEN: AtomicU64 = AtomicU64::new(0);

/// Returns the current overlay mutation generation (bumped on every draw/clear/pointer update).
pub fn current_generation() -> u64 {
    OVERLAY_GEN.load(Ordering::SeqCst)
}

fn bump_generation() -> u64 {
    OVERLAY_GEN.fetch_add(1, Ordering::SeqCst) + 1
}

pub const DEFAULT_ACCENT_COLOR: u32 = 0xFF6E_7BFF;
pub const NUMBER_BADGE_COLOR: u32 = 0xFF1F_2937;
pub const NUMBER_BADGE_BORDER: u32 = 0xFF6E_7BFF;
pub const MAX_VOICE_PICK_NUMBER: u32 = 48;

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WDA_EXCLUDEFROMCAPTURE: u32 = 0x0000_0011;

/// Declarative drawing commands for the transparent desktop overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OverlayCommand {
    Box {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        color: u32,
        id: Option<String>,
        label: Option<String>,
    },
    Circle {
        cx: i32,
        cy: i32,
        r: i32,
        color: u32,
        id: Option<String>,
    },
    Line {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        color: u32,
        id: Option<String>,
    },
    Arrow {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        color: u32,
        id: Option<String>,
    },
    Step {
        k: i32,
        x: i32,
        y: i32,
        text: String,
        color: u32,
        id: Option<String>,
    },
    Label {
        x: i32,
        y: i32,
        text: String,
        color: u32,
        id: Option<String>,
    },
    Number {
        n: u32,
        x: i32,
        y: i32,
        label: Option<String>,
    },
    Pointer {
        x: i32,
        y: i32,
        tap: bool,
    },
    Erase {
        id: String,
    },
    Clear,
}

/// Live diagnostics for the desktop overlay window.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OverlayStatus {
    pub active: bool,
    pub visible: bool,
    pub hwnd_valid: bool,
    pub excluded_from_capture: bool,
    pub affinity: u32,
    pub shape_count: usize,
    pub active_shapes: usize,
    pub numbers_shown: bool,
    pub pointer: Option<(i32, i32, bool)>,
    pub virtual_bounds: (i32, i32, i32, i32),
}

// ============================================================================
// DECLARATIVE DRAW GRAMMAR PARSER
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    text: String,
    quoted: bool,
}

fn tokenize(input: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' || ch == '\'' {
            let quote = ch;
            chars.next();
            let mut s = String::new();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(esc) = chars.next() {
                        match esc {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            '"' => s.push('"'),
                            '\'' => s.push('\''),
                            '\\' => s.push('\\'),
                            other => s.push(other),
                        }
                    }
                } else if c == quote {
                    closed = true;
                    break;
                } else {
                    s.push(c);
                }
            }
            if !closed {
                return Err("Unterminated quoted string in draw command".to_string());
            }
            tokens.push(Token {
                text: s,
                quoted: true,
            });
            continue;
        }

        // Handle key="quoted value" as a single token
        let mut s = String::new();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            if c == '"' || c == '\'' {
                let quote = c;
                chars.next();
                let mut closed = false;
                while let Some(qc) = chars.next() {
                    if qc == '\\' {
                        if let Some(esc) = chars.next() {
                            match esc {
                                'n' => s.push('\n'),
                                't' => s.push('\t'),
                                '"' => s.push('"'),
                                '\'' => s.push('\''),
                                '\\' => s.push('\\'),
                                other => s.push(other),
                            }
                        }
                    } else if qc == quote {
                        closed = true;
                        break;
                    } else {
                        s.push(qc);
                    }
                }
                if !closed {
                    return Err("Unterminated quoted attribute value in draw command".to_string());
                }
            } else {
                s.push(c);
                chars.next();
            }
        }
        if !s.is_empty() {
            tokens.push(Token {
                text: s,
                quoted: false,
            });
        }
    }

    Ok(tokens)
}

fn parse_hex_color(raw: &str) -> Result<u32, String> {
    let hex = raw.trim().trim_start_matches('#');
    match hex.len() {
        3 => {
            let mut chars = hex.chars();
            let r = u8::from_str_radix(&format!("{0}{0}", chars.next().unwrap()), 16)
                .map_err(|_| format!("Invalid color '{}'", raw))?;
            let g = u8::from_str_radix(&format!("{0}{0}", chars.next().unwrap()), 16)
                .map_err(|_| format!("Invalid color '{}'", raw))?;
            let b = u8::from_str_radix(&format!("{0}{0}", chars.next().unwrap()), 16)
                .map_err(|_| format!("Invalid color '{}'", raw))?;
            Ok(0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
        }
        6 => {
            let rgb = u32::from_str_radix(hex, 16)
                .map_err(|_| format!("Invalid color '{}'", raw))?;
            Ok(0xFF00_0000 | rgb)
        }
        8 => u32::from_str_radix(hex, 16).map_err(|_| format!("Invalid color '{}'", raw)),
        _ => Err(format!(
            "Invalid color '{}' (expected #RGB, #RRGGBB, or #AARRGGBB)",
            raw
        )),
    }
}

fn parse_i32(tok: &Token, name: &str) -> Result<i32, String> {
    tok.text
        .parse::<i32>()
        .or_else(|_| tok.text.parse::<f64>().map(|f| f.round() as i32))
        .map_err(|_| format!("Expected integer for '{}', got '{}'", name, tok.text))
}

fn parse_attrs(tokens: &[Token]) -> Result<(u32, Option<String>, Option<String>), String> {
    let mut color = DEFAULT_ACCENT_COLOR;
    let mut id: Option<String> = None;
    let mut label: Option<String> = None;

    for tok in tokens {
        if let Some(rest) = tok.text.strip_prefix('@') {
            if rest.is_empty() {
                return Err("Empty @id attribute".to_string());
            }
            id = Some(rest.to_string());
        } else if let Some(val) = tok
            .text
            .strip_prefix("color=")
            .or_else(|| tok.text.strip_prefix("c="))
        {
            color = parse_hex_color(val)?;
        } else if let Some(val) = tok.text.strip_prefix("label=") {
            label = Some(val.to_string());
        } else if let Some(val) = tok.text.strip_prefix("id=") {
            let clean = val.trim_start_matches('@');
            if !clean.is_empty() {
                id = Some(clean.to_string());
            }
        } else {
            return Err(format!("Unexpected token '{}' in draw command", tok.text));
        }
    }

    Ok((color, id, label))
}

/// Parses a single declarative overlay draw command string.
pub fn parse_draw_command(line: &str) -> Result<OverlayCommand, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("Empty draw command".to_string());
    }
    let tokens = tokenize(trimmed)?;
    let cmd = tokens[0].text.to_ascii_lowercase();
    let args = &tokens[1..];

    match cmd.as_str() {
        "box" | "rect" => {
            if args.len() < 4 {
                return Err("box requires 4 coordinates: box x y w h".to_string());
            }
            let x = parse_i32(&args[0], "x")?;
            let y = parse_i32(&args[1], "y")?;
            let w = parse_i32(&args[2], "w")?;
            let h = parse_i32(&args[3], "h")?;
            if w <= 0 || h <= 0 {
                return Err("box width and height must be positive".to_string());
            }
            let (color, id, label) = parse_attrs(&args[4..])?;
            Ok(OverlayCommand::Box {
                x,
                y,
                w,
                h,
                color,
                id,
                label,
            })
        }
        "circle" | "ring" => {
            if args.len() < 3 {
                return Err("circle requires 3 parameters: circle cx cy r".to_string());
            }
            let cx = parse_i32(&args[0], "cx")?;
            let cy = parse_i32(&args[1], "cy")?;
            let r = parse_i32(&args[2], "r")?;
            if r <= 0 {
                return Err("circle radius must be positive".to_string());
            }
            let (color, id, _label) = parse_attrs(&args[3..])?;
            Ok(OverlayCommand::Circle {
                cx,
                cy,
                r,
                color,
                id,
            })
        }
        "line" => {
            if args.len() < 4 {
                return Err("line requires 4 coordinates: line x1 y1 x2 y2".to_string());
            }
            let x1 = parse_i32(&args[0], "x1")?;
            let y1 = parse_i32(&args[1], "y1")?;
            let x2 = parse_i32(&args[2], "x2")?;
            let y2 = parse_i32(&args[3], "y2")?;
            let (color, id, _label) = parse_attrs(&args[4..])?;
            Ok(OverlayCommand::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                id,
            })
        }
        "arrow" => {
            if args.len() < 4 {
                return Err("arrow requires 4 coordinates: arrow x1 y1 x2 y2".to_string());
            }
            let x1 = parse_i32(&args[0], "x1")?;
            let y1 = parse_i32(&args[1], "y1")?;
            let x2 = parse_i32(&args[2], "x2")?;
            let y2 = parse_i32(&args[3], "y2")?;
            let (color, id, _label) = parse_attrs(&args[4..])?;
            Ok(OverlayCommand::Arrow {
                x1,
                y1,
                x2,
                y2,
                color,
                id,
            })
        }
        "step" => {
            if args.len() < 4 {
                return Err("step requires: step k x y \"text\"".to_string());
            }
            let k = parse_i32(&args[0], "k")?;
            let x = parse_i32(&args[1], "x")?;
            let y = parse_i32(&args[2], "y")?;
            let text = args[3].text.clone();
            let (color, id, _label) = parse_attrs(&args[4..])?;
            Ok(OverlayCommand::Step {
                k,
                x,
                y,
                text,
                color,
                id,
            })
        }
        "label" | "text" => {
            if args.len() < 3 {
                return Err("label requires: label x y \"text\"".to_string());
            }
            let x = parse_i32(&args[0], "x")?;
            let y = parse_i32(&args[1], "y")?;
            let text = args[2].text.clone();
            let (color, id, _label) = parse_attrs(&args[3..])?;
            Ok(OverlayCommand::Label {
                x,
                y,
                text,
                color,
                id,
            })
        }
        "number" | "badge" => {
            if args.len() < 3 {
                return Err("number requires: number n x y [label=\"...\"]".to_string());
            }
            let n_raw = parse_i32(&args[0], "n")?;
            if !(1..=MAX_VOICE_PICK_NUMBER as i32).contains(&n_raw) {
                return Err(format!(
                    "number badge must be in 1..={}, got {}",
                    MAX_VOICE_PICK_NUMBER, n_raw
                ));
            }
            let x = parse_i32(&args[1], "x")?;
            let y = parse_i32(&args[2], "y")?;
            let (_color, _id, label) = parse_attrs(&args[3..])?;
            Ok(OverlayCommand::Number {
                n: n_raw as u32,
                x,
                y,
                label,
            })
        }
        "pointer" | "cursor" => {
            if args.len() < 2 {
                return Err("pointer requires: pointer x y [tap]".to_string());
            }
            let x = parse_i32(&args[0], "x")?;
            let y = parse_i32(&args[1], "y")?;
            let mut tap = false;
            for tok in &args[2..] {
                if tok.text.eq_ignore_ascii_case("tap")
                    || tok.text.eq_ignore_ascii_case("click")
                {
                    tap = true;
                } else {
                    return Err(format!("Unexpected token '{}' in pointer command", tok.text));
                }
            }
            Ok(OverlayCommand::Pointer { x, y, tap })
        }
        "erase" | "remove" => {
            if args.len() != 1 {
                return Err("erase requires exactly one @id argument".to_string());
            }
            let id = args[0].text.trim_start_matches('@').to_string();
            if id.is_empty() {
                return Err("erase requires a non-empty @id".to_string());
            }
            Ok(OverlayCommand::Erase { id })
        }
        "clear" => Ok(OverlayCommand::Clear),
        other => Err(format!("Unknown overlay draw command '{}'", other)),
    }
}

// ============================================================================
// PURE-RUST PREMULTIPLIED BGRA SOFTWARE RASTERIZER
// ============================================================================

/// A text draw call recorded during rasterization so Windows GDI can blit crisp
/// font glyphs into the backing DIB section with RGB-delta alpha fixup.
#[derive(Debug, Clone)]
pub(crate) struct TextDrawOp {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub text: String,
    pub color: u32,
    pub font_size: i32,
    pub center: bool,
    pub bold: bool,
}

/// Premultiplied BGRA pixel surface matching Windows 32-bit top-down DIB layout.
pub(crate) struct Surface {
    pub width: i32,
    pub height: i32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub text_ops: Vec<TextDrawOp>,
}

impl Surface {
    #[inline]
    fn blend_px(buf: &mut [u8], width: i32, height: i32, x: i32, y: i32, argb: u32, coverage: f32) {
        if x < 0 || y < 0 || x >= width || y >= height || coverage <= 0.001 {
            return;
        }
        let src_a = (((argb >> 24) & 0xFF) as f32 / 255.0) * coverage.clamp(0.0, 1.0);
        if src_a <= 0.001 {
            return;
        }
        let src_r = ((argb >> 16) & 0xFF) as f32;
        let src_g = ((argb >> 8) & 0xFF) as f32;
        let src_b = (argb & 0xFF) as f32;

        let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
        if idx + 3 >= buf.len() {
            return;
        }

        let inv_a = 1.0 - src_a;
        let dst_b = buf[idx] as f32;
        let dst_g = buf[idx + 1] as f32;
        let dst_r = buf[idx + 2] as f32;
        let dst_a = buf[idx + 3] as f32 / 255.0;

        let out_a = src_a + dst_a * inv_a;
        let out_b = src_b * src_a + dst_b * inv_a;
        let out_g = src_g * src_a + dst_g * inv_a;
        let out_r = src_r * src_a + dst_r * inv_a;

        buf[idx] = out_b.round().clamp(0.0, 255.0) as u8;
        buf[idx + 1] = out_g.round().clamp(0.0, 255.0) as u8;
        buf[idx + 2] = out_r.round().clamp(0.0, 255.0) as u8;
        buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    fn sd_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
        let qx = (px - cx).abs() - (hw - r);
        let qy = (py - cy).abs() - (hh - r);
        let ox = qx.max(0.0);
        let oy = qy.max(0.0);
        (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
    }

    pub fn draw_rounded_rect_fill(
        &self,
        buf: &mut [u8],
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: f32,
        argb: u32,
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let hw = w as f32 * 0.5;
        let hh = h as f32 * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let cx = x as f32 + hw;
        let cy = y as f32 + hh;

        let x0 = (x - 1).max(0);
        let y0 = (y - 1).max(0);
        let x1 = (x + w + 1).min(self.width - 1);
        let y1 = (y + h + 1).min(self.height - 1);

        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = Self::sd_rounded_rect(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hw, hh, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    Self::blend_px(buf, self.width, self.height, px, py, argb, cov);
                }
            }
        }
    }

    pub fn draw_rounded_rect_stroke(
        &self,
        buf: &mut [u8],
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        radius: f32,
        thickness: f32,
        argb: u32,
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        let hw = w as f32 * 0.5;
        let hh = h as f32 * 0.5;
        let r = radius.min(hw).min(hh).max(0.0);
        let cx = x as f32 + hw;
        let cy = y as f32 + hh;
        let half_t = thickness * 0.5;
        let pad = (half_t + 2.0).ceil() as i32;

        let x0 = (x - pad).max(0);
        let y0 = (y - pad).max(0);
        let x1 = (x + w + pad).min(self.width - 1);
        let y1 = (y + h + pad).min(self.height - 1);

        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = Self::sd_rounded_rect(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hw, hh, r);
                // Skip pixels far inside or far outside the stroke band for speed
                if d < -(half_t + 1.5) || d > (half_t + 1.5) {
                    continue;
                }
                let cov = (half_t + 0.5 - d.abs()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    Self::blend_px(buf, self.width, self.height, px, py, argb, cov);
                }
            }
        }
    }

    pub fn draw_filled_circle(&self, buf: &mut [u8], cx: i32, cy: i32, r: f32, argb: u32) {
        let pad = (r + 2.0).ceil() as i32;
        let x0 = (cx - pad).max(0);
        let y0 = (cy - pad).max(0);
        let x1 = (cx + pad).min(self.width - 1);
        let y1 = (cy + pad).min(self.height - 1);
        let fcx = cx as f32 + 0.5;
        let fcy = cy as f32 + 0.5;

        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - fcx;
                let dy = py as f32 + 0.5 - fcy;
                let d = (dx * dx + dy * dy).sqrt() - r;
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    Self::blend_px(buf, self.width, self.height, px, py, argb, cov);
                }
            }
        }
    }

    pub fn draw_ring(&self, buf: &mut [u8], cx: i32, cy: i32, r: f32, thickness: f32, argb: u32) {
        let half_t = thickness * 0.5;
        let pad = (r + half_t + 2.0).ceil() as i32;
        let x0 = (cx - pad).max(0);
        let y0 = (cy - pad).max(0);
        let x1 = (cx + pad).min(self.width - 1);
        let y1 = (cy + pad).min(self.height - 1);
        let fcx = cx as f32 + 0.5;
        let fcy = cy as f32 + 0.5;

        for py in y0..=y1 {
            for px in x0..=x1 {
                let dx = px as f32 + 0.5 - fcx;
                let dy = py as f32 + 0.5 - fcy;
                let d = ((dx * dx + dy * dy).sqrt() - r).abs();
                let cov = (half_t + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    Self::blend_px(buf, self.width, self.height, px, py, argb, cov);
                }
            }
        }
    }

    pub fn draw_thick_line(
        &self,
        buf: &mut [u8],
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
        thickness: f32,
        argb: u32,
    ) {
        let half_t = thickness * 0.5;
        let pad = (half_t + 2.0).ceil() as i32;
        let min_x = (x1.min(x2) - pad).max(0);
        let max_x = (x1.max(x2) + pad).min(self.width - 1);
        let min_y = (y1.min(y2) - pad).max(0);
        let max_y = (y1.max(y2) + pad).min(self.height - 1);

        let ax = x1 as f32 + 0.5;
        let ay = y1 as f32 + 0.5;
        let bx = x2 as f32 + 0.5;
        let by = y2 as f32 + 0.5;
        let vx = bx - ax;
        let vy = by - ay;
        let len_sq = (vx * vx + vy * vy).max(0.0001);

        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let t = (((fx - ax) * vx + (fy - ay) * vy) / len_sq).clamp(0.0, 1.0);
                let cx = ax + t * vx;
                let cy = ay + t * vy;
                let dx = fx - cx;
                let dy = fy - cy;
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (half_t + 0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    Self::blend_px(buf, self.width, self.height, px, py, argb, cov);
                }
            }
        }
    }

    pub fn draw_filled_triangle(
        &self,
        buf: &mut [u8],
        p0: (f32, f32),
        p1: (f32, f32),
        p2: (f32, f32),
        argb: u32,
    ) {
        let min_x = p0.0.min(p1.0).min(p2.0).floor() as i32 - 1;
        let max_x = p0.0.max(p1.0).max(p2.0).ceil() as i32 + 1;
        let min_y = p0.1.min(p1.1).min(p2.1).floor() as i32 - 1;
        let max_y = p0.1.max(p1.1).max(p2.1).ceil() as i32 + 1;

        let x0 = min_x.max(0);
        let y0 = min_y.max(0);
        let x1 = max_x.min(self.width - 1);
        let y1 = max_y.min(self.height - 1);

        let edge = |a: (f32, f32), b: (f32, f32), p: (f32, f32)| -> f32 {
            (p.0 - a.0) * (b.1 - a.1) - (p.1 - a.1) * (b.0 - a.0)
        };
        let area = edge(p0, p1, p2);
        if area.abs() < 0.001 {
            return;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };

        for py in y0..=y1 {
            for px in x0..=x1 {
                let p = (px as f32 + 0.5, py as f32 + 0.5);
                let e0 = edge(p0, p1, p) * sign;
                let e1 = edge(p1, p2, p) * sign;
                let e2 = edge(p2, p0, p) * sign;
                if e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0 {
                    Self::blend_px(buf, self.width, self.height, px, py, argb, 1.0);
                }
            }
        }
    }

    pub fn draw_arrow(&self, buf: &mut [u8], x1: i32, y1: i32, x2: i32, y2: i32, argb: u32) {
        let dx = (x2 - x1) as f32;
        let dy = (y2 - y1) as f32;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            self.draw_filled_circle(buf, x2, y2, 4.0, argb);
            return;
        }
        let ux = dx / len;
        let uy = dy / len;
        let head_len = 16.0f32.min(len * 0.45);
        let head_w = 7.5f32;

        let shaft_end_x = (x2 as f32 - ux * (head_len * 0.65)).round() as i32;
        let shaft_end_y = (y2 as f32 - uy * (head_len * 0.65)).round() as i32;

        // Subtle dark halo for contrast on light backgrounds
        self.draw_thick_line(buf, x1, y1, shaft_end_x, shaft_end_y, 5.5, 0x8800_0000);
        self.draw_thick_line(buf, x1, y1, shaft_end_x, shaft_end_y, 3.0, argb);

        let tip = (x2 as f32 + 0.5, y2 as f32 + 0.5);
        let base_x = tip.0 - ux * head_len;
        let base_y = tip.1 - uy * head_len;
        let perp_x = -uy * head_w;
        let perp_y = ux * head_w;
        let left = (base_x + perp_x, base_y + perp_y);
        let right = (base_x - perp_x, base_y - perp_y);
        self.draw_filled_triangle(buf, tip, left, right, argb);
    }

    fn draw_pill_label(&mut self, buf: &mut [u8], x: i32, y: i32, text: &str, bg_argb: u32) {
        if text.is_empty() {
            return;
        }
        let est_w = ((text.chars().count() as i32) * 8 + 18).clamp(32, 380);
        let h = 24;
        self.draw_rounded_rect_fill(buf, x, y, est_w, h, 8.0, 0xEB0F_172A);
        self.draw_rounded_rect_stroke(buf, x, y, est_w, h, 8.0, 1.5, bg_argb);
        self.text_ops.push(TextDrawOp {
            x: x + 8,
            y,
            w: est_w - 16,
            h,
            text: text.to_string(),
            color: 0xFFFF_FFFF,
            font_size: 13,
            center: false,
            bold: true,
        });
    }

    pub fn draw_pointer(&self, buf: &mut [u8], x: i32, y: i32, tap: bool) {
        if tap {
            self.draw_ring(buf, x, y, 22.0, 2.5, 0xCC6E_7BFF);
            self.draw_ring(buf, x, y, 12.0, 2.0, 0x99A5_B4FC);
        }
        // Soft glow ring
        self.draw_filled_circle(buf, x, y, 7.0, 0x446E_7BFF);

        let fx = x as f32;
        let fy = y as f32;
        // Crisp arrow polygon (shadow + border + indigo fill)
        self.draw_filled_triangle(
            buf,
            (fx, fy),
            (fx + 1.0, fy + 22.0),
            (fx + 17.0, fy + 15.0),
            0xDD0F_172A,
        );
        self.draw_filled_triangle(
            buf,
            (fx + 1.0, fy + 2.0),
            (fx + 2.0, fy + 19.0),
            (fx + 14.0, fy + 14.0),
            DEFAULT_ACCENT_COLOR,
        );
        self.draw_filled_circle(buf, x, y, 2.5, 0xFFFF_FFFF);
    }

    pub fn render_command(&mut self, buf: &mut [u8], cmd: &OverlayCommand) {
        match cmd {
            OverlayCommand::Box {
                x,
                y,
                w,
                h,
                color,
                label,
                ..
            } => {
                let lx = x - self.origin_x;
                let ly = y - self.origin_y;
                let fill = (*color & 0x00FF_FFFF) | 0x2200_0000;
                self.draw_rounded_rect_fill(buf, lx, ly, *w, *h, 6.0, fill);
                self.draw_rounded_rect_stroke(buf, lx, ly, *w, *h, 6.0, 3.0, *color);
                if let Some(ref text) = label {
                    let pill_y = (ly - 28).max(2);
                    self.draw_pill_label(buf, lx, pill_y, text, *color);
                }
            }
            OverlayCommand::Circle {
                cx, cy, r, color, ..
            } => {
                let lx = cx - self.origin_x;
                let ly = cy - self.origin_y;
                self.draw_ring(buf, lx, ly, *r as f32, 3.5, *color);
            }
            OverlayCommand::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                ..
            } => {
                self.draw_thick_line(
                    buf,
                    x1 - self.origin_x,
                    y1 - self.origin_y,
                    x2 - self.origin_x,
                    y2 - self.origin_y,
                    3.0,
                    *color,
                );
            }
            OverlayCommand::Arrow {
                x1,
                y1,
                x2,
                y2,
                color,
                ..
            } => {
                self.draw_arrow(
                    buf,
                    x1 - self.origin_x,
                    y1 - self.origin_y,
                    x2 - self.origin_x,
                    y2 - self.origin_y,
                    *color,
                );
            }
            OverlayCommand::Step {
                k,
                x,
                y,
                text,
                color,
                ..
            } => {
                let lx = x - self.origin_x;
                let ly = y - self.origin_y;
                self.draw_filled_circle(buf, lx, ly, 14.0, *color);
                self.draw_ring(buf, lx, ly, 14.0, 2.0, 0xFFFF_FFFF);
                self.text_ops.push(TextDrawOp {
                    x: lx - 14,
                    y: ly - 14,
                    w: 28,
                    h: 28,
                    text: k.to_string(),
                    color: 0xFFFF_FFFF,
                    font_size: 14,
                    center: true,
                    bold: true,
                });
                if !text.is_empty() {
                    self.draw_pill_label(buf, lx + 20, ly - 12, text, *color);
                }
            }
            OverlayCommand::Label {
                x, y, text, color, ..
            } => {
                let lx = x - self.origin_x;
                let ly = y - self.origin_y;
                self.draw_pill_label(buf, lx, ly, text, *color);
            }
            OverlayCommand::Number { n, x, y, label } => {
                let lx = x - self.origin_x;
                let ly = y - self.origin_y;
                let badge_w = if *n >= 10 { 28 } else { 24 };
                let badge_h = 22;
                let bx = lx - badge_w / 2;
                let by = ly - badge_h / 2;
                self.draw_rounded_rect_fill(buf, bx, by, badge_w, badge_h, 6.0, NUMBER_BADGE_COLOR);
                self.draw_rounded_rect_stroke(
                    buf,
                    bx,
                    by,
                    badge_w,
                    badge_h,
                    6.0,
                    2.0,
                    NUMBER_BADGE_BORDER,
                );
                self.text_ops.push(TextDrawOp {
                    x: bx,
                    y: by,
                    w: badge_w,
                    h: badge_h,
                    text: n.to_string(),
                    color: 0xFFFF_FFFF,
                    font_size: 12,
                    center: true,
                    bold: true,
                });
                if let Some(ref lbl) = label {
                    if !lbl.is_empty() && lbl.len() <= 24 {
                        self.draw_pill_label(buf, bx + badge_w + 4, by, lbl, NUMBER_BADGE_BORDER);
                    }
                }
            }
            OverlayCommand::Pointer { x, y, tap } => {
                self.draw_pointer(buf, x - self.origin_x, y - self.origin_y, *tap);
            }
            OverlayCommand::Erase { .. } | OverlayCommand::Clear => {}
        }
    }
}

// ============================================================================
// SHARED OVERLAY STATE
// ============================================================================

#[derive(Default)]
struct OverlayState {
    shapes: Vec<(Option<String>, OverlayCommand)>,
    pointer: Option<(i32, i32, bool)>,
    status: OverlayStatus,
}

fn overlay_state() -> &'static Mutex<OverlayState> {
    static STATE: OnceLock<Mutex<OverlayState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(OverlayState::default()))
}

fn apply_commands_to_state(state: &mut OverlayState, commands: Vec<OverlayCommand>) -> usize {
    let mut applied = 0usize;
    for cmd in commands {
        match cmd {
            OverlayCommand::Clear => {
                state.shapes.clear();
                state.pointer = None;
                applied += 1;
            }
            OverlayCommand::Erase { ref id } => {
                state
                    .shapes
                    .retain(|(existing_id, _)| existing_id.as_deref() != Some(id.as_str()));
                applied += 1;
            }
            OverlayCommand::Pointer { x, y, tap } => {
                state.pointer = Some((x, y, tap));
                applied += 1;
            }
            other => {
                let id = match &other {
                    OverlayCommand::Box { id, .. }
                    | OverlayCommand::Circle { id, .. }
                    | OverlayCommand::Line { id, .. }
                    | OverlayCommand::Arrow { id, .. }
                    | OverlayCommand::Step { id, .. }
                    | OverlayCommand::Label { id, .. } => id.clone(),
                    _ => None,
                };
                if let Some(ref existing) = id {
                    state
                        .shapes
                        .retain(|(eid, _)| eid.as_deref() != Some(existing.as_str()));
                }
                state.shapes.push((id, other));
                applied += 1;
            }
        }
    }
    state.status.shape_count = state.shapes.len();
    state.status.active_shapes = state.shapes.len();
    state.status.pointer = state.pointer;
    state.status.active = !state.shapes.is_empty() || state.pointer.is_some();
    state.status.visible = state.status.active;
    state.status.numbers_shown = state
        .shapes
        .iter()
        .any(|(_, cmd)| matches!(cmd, OverlayCommand::Number { .. }));
    applied
}

// ============================================================================
// WINDOWS LAYERED OVERLAY WINDOW (dedicated message-loop thread)
// ============================================================================

#[cfg(target_os = "windows")]
mod win32_overlay {
    use super::*;
    use std::ffi::c_void;
    use std::sync::mpsc;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, SelectObject,
        SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
        DIB_RGB_COLORS, FF_SWISS, FW_BOLD, FW_NORMAL, HDC, OUT_DEFAULT_PRECIS, TRANSPARENT,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics,
        GetWindowDisplayAffinity, PostMessageW, RegisterClassExW, SetWindowDisplayAffinity,
        ShowWindow, TranslateMessage, UpdateLayeredWindow, UpdateLayeredWindowIndirect, MSG,
        SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE,
        SW_SHOWNOACTIVATE, ULW_ALPHA, UPDATELAYEREDWINDOWINFO, WNDCLASSEXW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const WM_APP_RENDER: u32 = 0x8001;
    const DT_CENTER: u32 = 0x0001;
    const DT_LEFT: u32 = 0x0000;
    const DT_VCENTER: u32 = 0x0004;
    const DT_SINGLELINE: u32 = 0x0020;
    const DT_NOPREFIX: u32 = 0x0800;

    #[link(name = "user32")]
    extern "system" {
        fn DrawTextW(hdc: HDC, lpch_text: *const u16, cch_text: i32, lprc: *mut RECT, format: u32) -> i32;
    }

    struct OverlayThreadHandle {
        hwnd_raw: usize,
    }

    fn thread_handle() -> Result<HWND, String> {
        static HANDLE: OnceLock<Result<OverlayThreadHandle, String>> = OnceLock::new();
        let res = HANDLE.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<Result<usize, String>>();
            std::thread::Builder::new()
                .name("joren-overlay".to_string())
                .spawn(move || unsafe {
                    run_overlay_thread(tx);
                })
                .map_err(|e| format!("Failed to spawn overlay thread: {}", e))?;

            let hwnd_raw = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .map_err(|e| format!("Overlay window initialization timed out: {}", e))??;
            Ok(OverlayThreadHandle { hwnd_raw })
        });
        match res {
            Ok(h) => Ok(h.hwnd_raw as HWND),
            Err(e) => Err(e.clone()),
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_APP_RENDER {
            render_snapshot_to_hwnd(hwnd);
            return 0;
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn run_overlay_thread(tx: mpsc::Sender<Result<usize, String>>) {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = to_wide("JorenOverlayWindowClass");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: std::ptr::null_mut(),
        };
        RegisterClassExW(&wc);

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        let ex_style = WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE;

        let hwnd = CreateWindowExW(
            ex_style,
            class_name.as_ptr(),
            to_wide("Joren Overlay").as_ptr(),
            WS_POPUP,
            vx,
            vy,
            vw,
            vh,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );

        if hwnd.is_null() {
            let _ = tx.send(Err("CreateWindowExW failed for overlay window".to_string()));
            return;
        }

        // Exclude Joren's own overlay from screenshots/screen captures
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let mut affinity: u32 = 0;
        let affinity_ok = GetWindowDisplayAffinity(hwnd, &mut affinity) != 0;
        let excluded = affinity_ok && (affinity & WDA_EXCLUDEFROMCAPTURE) == WDA_EXCLUDEFROMCAPTURE;

        if let Ok(mut guard) = overlay_state().lock() {
            guard.status.hwnd_valid = true;
            guard.status.affinity = affinity;
            guard.status.excluded_from_capture = excluded;
            guard.status.virtual_bounds = (vx, vy, vw, vh);
        }

        let _ = tx.send(Ok(hwnd as usize));

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe fn draw_gdi_text_with_alpha_fixup(
        hdc: HDC,
        pixels: &mut [u8],
        buf_w: i32,
        buf_h: i32,
        ops: &[TextDrawOp],
    ) {
        if ops.is_empty() {
            return;
        }
        let face = to_wide("Segoe UI");
        SetBkMode(hdc, TRANSPARENT as i32);

        for op in ops {
            let x0 = op.x.max(0);
            let y0 = op.y.max(0);
            let x1 = (op.x + op.w).min(buf_w);
            let y1 = (op.y + op.h).min(buf_h);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let rw = (x1 - x0) as usize;
            let rh = (y1 - y0) as usize;
            let mut backup = vec![0u8; rw * rh * 4];
            for row in 0..rh {
                let src_off = ((y0 as usize + row) * buf_w as usize + x0 as usize) * 4;
                let dst_off = row * rw * 4;
                backup[dst_off..dst_off + rw * 4].copy_from_slice(&pixels[src_off..src_off + rw * 4]);
            }

            let weight = if op.bold { FW_BOLD } else { FW_NORMAL };
            let hfont = CreateFontW(
                -op.font_size,
                0,
                0,
                0,
                weight as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                (DEFAULT_PITCH as u32) | (FF_SWISS as u32),
                face.as_ptr(),
            );
            let old_font = if !hfont.is_null() {
                SelectObject(hdc, hfont as *mut c_void)
            } else {
                std::ptr::null_mut()
            };

            let r = (op.color >> 16) & 0xFF;
            let g = (op.color >> 8) & 0xFF;
            let b = op.color & 0xFF;
            let colorref = r | (g << 8) | (b << 16);
            SetTextColor(hdc, colorref);

            let mut rect = RECT {
                left: op.x,
                top: op.y,
                right: op.x + op.w,
                bottom: op.y + op.h,
            };
            let wide: Vec<u16> = op.text.encode_utf16().collect();
            let align = if op.center { DT_CENTER } else { DT_LEFT };
            DrawTextW(
                hdc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut rect,
                align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );

            if !old_font.is_null() {
                SelectObject(hdc, old_font);
            }
            if !hfont.is_null() {
                DeleteObject(hfont as *mut c_void);
            }

            // GDI clears alpha to 0 on drawn text pixels — restore opaque alpha for any pixel
            // whose RGB changed (keeping background alpha where untouched).
            for row in 0..rh {
                let off = ((y0 as usize + row) * buf_w as usize + x0 as usize) * 4;
                let bk_off = row * rw * 4;
                for col in 0..rw {
                    let i = off + col * 4;
                    let k = bk_off + col * 4;
                    if pixels[i] != backup[k]
                        || pixels[i + 1] != backup[k + 1]
                        || pixels[i + 2] != backup[k + 2]
                    {
                        pixels[i + 3] = 255;
                    }
                }
            }
        }
    }

    unsafe fn render_snapshot_to_hwnd(hwnd: HWND) {
        let (shapes, pointer) = {
            let guard = match overlay_state().lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            (
                guard.shapes.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>(),
                guard.pointer,
            )
        };

        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        if let Ok(mut guard) = overlay_state().lock() {
            guard.status.virtual_bounds = (vx, vy, vw, vh);
        }

        if shapes.is_empty() && pointer.is_none() {
            ShowWindow(hwnd, SW_HIDE);
            return;
        }

        let mem_dc = CreateCompatibleDC(std::ptr::null_mut());
        if mem_dc.is_null() {
            return;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: vw,
                biHeight: -vh, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed(); 1],
        };

        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(
            mem_dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if hbmp.is_null() || bits.is_null() {
            DeleteDC(mem_dc);
            return;
        }

        let old_bmp = SelectObject(mem_dc, hbmp as *mut c_void);
        let total_bytes = (vw as usize) * (vh as usize) * 4;
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, total_bytes);
        pixels.fill(0);

        let mut surface = Surface {
            width: vw,
            height: vh,
            origin_x: vx,
            origin_y: vy,
            text_ops: Vec::new(),
        };

        for cmd in &shapes {
            surface.render_command(pixels, cmd);
        }
        if let Some((px, py, tap)) = pointer {
            surface.draw_pointer(pixels, px - vx, py - vy, tap);
        }

        draw_gdi_text_with_alpha_fixup(mem_dc, pixels, vw, vh, &surface.text_ops);

        let pt_dst = POINT { x: vx, y: vy };
        let size = SIZE { cx: vw, cy: vh };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let info = UPDATELAYEREDWINDOWINFO {
            cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
            hdcDst: std::ptr::null_mut(),
            pptDst: &pt_dst,
            psize: &size,
            hdcSrc: mem_dc,
            pptSrc: &pt_src,
            crKey: 0,
            pblend: &blend,
            dwFlags: ULW_ALPHA,
            prcDirty: std::ptr::null(),
        };

        let ok = UpdateLayeredWindowIndirect(hwnd, &info);
        if ok == 0 {
            let _ = UpdateLayeredWindow(
                hwnd,
                std::ptr::null_mut(),
                &pt_dst,
                &size,
                mem_dc,
                &pt_src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }

        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        SelectObject(mem_dc, old_bmp);
        DeleteObject(hbmp as *mut c_void);
        DeleteDC(mem_dc);
    }

    pub fn request_render() -> Result<(), String> {
        let hwnd = thread_handle()?;
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_RENDER, 0, 0);
        }
        Ok(())
    }
}

// ============================================================================
// PUBLIC API
// ============================================================================

/// Parses and applies declarative overlay draw commands.
pub fn draw(commands: Vec<String>) -> Result<usize, String> {
    let mut parsed = Vec::with_capacity(commands.len());
    for line in &commands {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        parsed.push(parse_draw_command(trimmed)?);
    }
    draw_parsed(parsed)
}

/// Applies already-parsed overlay draw commands and schedules a repaint.
pub fn draw_parsed(commands: Vec<OverlayCommand>) -> Result<usize, String> {
    let applied = {
        let mut guard = overlay_state()
            .lock()
            .map_err(|e| format!("Overlay state lock failed: {}", e))?;
        apply_commands_to_state(&mut guard, commands)
    };
    bump_generation();
    #[cfg(target_os = "windows")]
    win32_overlay::request_render()?;
    Ok(applied)
}

/// Clears all shapes and pointer graphics from the overlay window and hides it.
pub fn clear() -> Result<(), String> {
    {
        let mut guard = overlay_state()
            .lock()
            .map_err(|e| format!("Overlay state lock failed: {}", e))?;
        guard.shapes.clear();
        guard.pointer = None;
        guard.status.shape_count = 0;
        guard.status.active_shapes = 0;
        guard.status.pointer = None;
        guard.status.active = false;
        guard.status.visible = false;
        guard.status.numbers_shown = false;
    }
    bump_generation();
    #[cfg(target_os = "windows")]
    win32_overlay::request_render()?;
    Ok(())
}

/// Displays numbered voice-pick badges (1..=48) over the supplied UIA controls.
pub fn show_numbers(controls: &[crate::uia::UiaControl]) -> Result<usize, String> {
    let mut cmds = Vec::new();
    for ctrl in controls.iter().take(MAX_VOICE_PICK_NUMBER as usize) {
        let n = ctrl.index.clamp(1, MAX_VOICE_PICK_NUMBER);
        cmds.push(OverlayCommand::Number {
            n,
            x: ctrl.x.saturating_add(14),
            y: ctrl.y.saturating_add(12),
            label: if ctrl.name.is_empty() {
                None
            } else {
                Some(ctrl.name.chars().take(18).collect())
            },
        });
    }
    draw_parsed(cmds)
}

/// Moves the animated Joren cursor overlay to `(x, y)` with optional tap pulse.
pub fn move_pointer(x: i32, y: i32, tap: bool) -> Result<(), String> {
    {
        let mut guard = overlay_state()
            .lock()
            .map_err(|e| format!("Overlay state lock failed: {}", e))?;
        guard.pointer = Some((x, y, tap));
        guard.status.pointer = Some((x, y, tap));
        guard.status.active = true;
        guard.status.visible = true;
    }
    bump_generation();
    #[cfg(target_os = "windows")]
    win32_overlay::request_render()?;
    Ok(())
}

/// Returns the current overlay status including `WDA_EXCLUDEFROMCAPTURE` verification.
pub fn status() -> OverlayStatus {
    overlay_state()
        .lock()
        .map(|g| g.status.clone())
        .unwrap_or_default()
}

// ============================================================================
// UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_box_with_color_id_label() {
        let cmd = parse_draw_command(r#"box 10 20 300 40 color=#ff5500 @search label="Search Bar""#)
            .expect("should parse box");
        assert_eq!(
            cmd,
            OverlayCommand::Box {
                x: 10,
                y: 20,
                w: 300,
                h: 40,
                color: 0xFFFF_5500,
                id: Some("search".to_string()),
                label: Some("Search Bar".to_string()),
            }
        );
    }

    #[test]
    fn test_parse_circle_line_arrow() {
        assert_eq!(
            parse_draw_command("circle 100 200 25 @dot").unwrap(),
            OverlayCommand::Circle {
                cx: 100,
                cy: 200,
                r: 25,
                color: DEFAULT_ACCENT_COLOR,
                id: Some("dot".to_string()),
            }
        );
        assert_eq!(
            parse_draw_command("line 0 0 100 50 color=#0f0").unwrap(),
            OverlayCommand::Line {
                x1: 0,
                y1: 0,
                x2: 100,
                y2: 50,
                color: 0xFF00_FF00,
                id: None,
            }
        );
        assert_eq!(
            parse_draw_command("arrow 10 10 120 80 @ptr").unwrap(),
            OverlayCommand::Arrow {
                x1: 10,
                y1: 10,
                x2: 120,
                y2: 80,
                color: DEFAULT_ACCENT_COLOR,
                id: Some("ptr".to_string()),
            }
        );
    }

    #[test]
    fn test_parse_step_label_number_pointer_erase_clear() {
        assert_eq!(
            parse_draw_command(r#"step 1 50 60 "Click Submit" @s1"#).unwrap(),
            OverlayCommand::Step {
                k: 1,
                x: 50,
                y: 60,
                text: "Click Submit".to_string(),
                color: DEFAULT_ACCENT_COLOR,
                id: Some("s1".to_string()),
            }
        );
        assert_eq!(
            parse_draw_command(r#"label 200 300 "Here!""#).unwrap(),
            OverlayCommand::Label {
                x: 200,
                y: 300,
                text: "Here!".to_string(),
                color: DEFAULT_ACCENT_COLOR,
                id: None,
            }
        );
        assert_eq!(
            parse_draw_command(r#"number 12 400 500 label="Send""#).unwrap(),
            OverlayCommand::Number {
                n: 12,
                x: 400,
                y: 500,
                label: Some("Send".to_string()),
            }
        );
        assert!(parse_draw_command("number 49 10 10").is_err());
        assert!(parse_draw_command("number 0 10 10").is_err());
        assert_eq!(
            parse_draw_command("pointer 500 600 tap").unwrap(),
            OverlayCommand::Pointer {
                x: 500,
                y: 600,
                tap: true,
            }
        );
        assert_eq!(
            parse_draw_command("erase @s1").unwrap(),
            OverlayCommand::Erase {
                id: "s1".to_string(),
            }
        );
        assert_eq!(parse_draw_command("clear").unwrap(), OverlayCommand::Clear);
    }

    #[test]
    fn test_software_rasterizer_writes_alpha_pixels() {
        let mut buf = vec![0u8; 64 * 64 * 4];
        let mut surface = Surface {
            width: 64,
            height: 64,
            origin_x: 0,
            origin_y: 0,
            text_ops: Vec::new(),
        };
        let cmd = parse_draw_command("box 8 8 40 24 color=#6E7BFF").unwrap();
        surface.render_command(&mut buf, &cmd);
        let non_zero_alpha = buf.chunks_exact(4).filter(|px| px[3] > 0).count();
        assert!(non_zero_alpha > 50, "Expected rasterized box pixels");
    }

    #[test]
    fn test_apply_commands_replaces_and_erases_by_id() {
        let mut state = OverlayState::default();
        apply_commands_to_state(
            &mut state,
            vec![
                parse_draw_command("box 1 2 30 40 @a").unwrap(),
                parse_draw_command("box 5 6 30 40 @a").unwrap(),
                parse_draw_command("circle 10 10 5 @b").unwrap(),
            ],
        );
        assert_eq!(state.shapes.len(), 2);
        apply_commands_to_state(&mut state, vec![parse_draw_command("erase @a").unwrap()]);
        assert_eq!(state.shapes.len(), 1);
        apply_commands_to_state(&mut state, vec![OverlayCommand::Clear]);
        assert!(state.shapes.is_empty());
        assert!(!state.status.active);
    }
}
