//! Small animation toolkit: easing curves and colour maths. Every animation
//! in the game is a pure function of "time since it started", so rendering
//! never has to sleep or block.

use ratatui::style::Color;
use std::time::Instant;

pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    1.0 - (1.0 - t).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub fn ease_out_back(t: f32) -> f32 {
    let t = clamp01(t);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Progress 0..=1 of an animation that started at `start` and lasts `ms`.
pub fn progress(start: Instant, now: Instant, ms: u64) -> f32 {
    clamp01(now.saturating_duration_since(start).as_secs_f32() / (ms as f32 / 1000.0))
}

pub fn elapsed_ms(start: Instant, now: Instant) -> u64 {
    now.saturating_duration_since(start).as_millis() as u64
}

fn rgb(c: Color) -> (f32, f32, f32) {
    match c {
        Color::Rgb(r, g, b) => (r as f32, g as f32, b as f32),
        Color::White => (255.0, 255.0, 255.0),
        Color::Black => (0.0, 0.0, 0.0),
        _ => (200.0, 200.0, 200.0),
    }
}

/// Linear blend between two colours.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = clamp01(t);
    let (ar, ag, ab) = rgb(a);
    let (br, bg, bb) = rgb(b);
    Color::Rgb(
        lerp(ar, br, t).round() as u8,
        lerp(ag, bg, t).round() as u8,
        lerp(ab, bb, t).round() as u8,
    )
}

pub fn hsv(h: f32, s: f32, v: f32) -> Color {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Color::Rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// Rainbow colour cycling with `phase` (1.0 = full cycle).
pub fn rainbow(phase: f32) -> Color {
    hsv(phase, 0.75, 1.0)
}

/// 0..1 sine pulse with the given period in seconds.
pub fn pulse(t: f32, period: f32) -> f32 {
    0.5 + 0.5 * (t / period * std::f32::consts::TAU).sin()
}

/// Cheap deterministic hash → 0..1, for sparkles and shimmer that must look
/// random but stay stable within a frame.
pub fn hash01(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9) ^ b.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}
