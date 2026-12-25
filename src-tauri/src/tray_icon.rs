use tauri::image::Image;

/// High-DPI 64x64 RGBA tray icon for crisp scaling across 100%, 125%, 150%, and 200% Windows DPI.
const ICON_SIZE: u32 = 64;

/// Bold 5x7 pixel font for razor-sharp numeric readouts inside the 64x64 radial ring.
fn glyph_rows_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [
            0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
        ],
        '1' => [
            0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
        ],
        '2' => [
            0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
        ],
        '3' => [
            0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
        ],
        '4' => [
            0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
        ],
        '5' => [
            0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
        ],
        '6' => [
            0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110,
        ],
        '7' => [
            0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
        ],
        '8' => [
            0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
        ],
        '9' => [
            0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b11100,
        ],
        '!' => [
            0b00100, 0b01110, 0b01110, 0b00100, 0b00100, 0b00000, 0b00100,
        ],
        '-' => [
            0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
        ],
        _ => [0; 7],
    }
}

fn draw_char_scaled(buf: &mut [u8], ch: char, ox: i32, oy: i32, scale: i32, color: [u8; 4]) {
    let rows = glyph_rows_5x7(ch);
    for (r_idx, row_bits) in rows.iter().enumerate() {
        for c_idx in 0..5 {
            if (row_bits & (1 << (4 - c_idx))) != 0 {
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = ox + (c_idx as i32) * scale + dx;
                        let y = oy + (r_idx as i32) * scale + dy;
                        if x >= 0 && x < ICON_SIZE as i32 && y >= 0 && y < ICON_SIZE as i32 {
                            let idx = ((y as u32 * ICON_SIZE + x as u32) * 4) as usize;
                            buf[idx] = color[0];
                            buf[idx + 1] = color[1];
                            buf[idx + 2] = color[2];
                            buf[idx + 3] = color[3];
                        }
                    }
                }
            }
        }
    }
}

fn blend_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

/// Renders a 64x64 anti-aliased RGBA system tray icon with a color-coded radial
/// quota ring and crisp scaled percentage digits in the center.
pub fn render_quota_tray_icon(fraction: Option<f64>, is_error: bool) -> Image<'static> {
    let size = ICON_SIZE as usize;
    let mut buf = vec![0u8; size * size * 4];

    let cx = (ICON_SIZE as f32 - 1.0) / 2.0;
    let cy = (ICON_SIZE as f32 - 1.0) / 2.0;
    let outer_r = 30.6_f32;
    let ring_outer = 29.0_f32;
    let ring_inner = 21.6_f32;

    let pct_val = fraction.map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u32);
    let ring_color: [u8; 3] = if is_error {
        [239, 68, 68]
    } else if let Some(p) = pct_val {
        if p >= 50 {
            [16, 185, 129]
        } else if p >= 20 {
            [245, 158, 11]
        } else {
            [239, 68, 68]
        }
    } else {
        [56, 189, 248]
    };

    let track_color: [u8; 3] = [38, 47, 64];
    let bg_color: [u8; 3] = [11, 15, 24];
    let sweep_limit = fraction.unwrap_or(0.0).clamp(0.0, 1.0) as f32 * std::f32::consts::TAU;

    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * ICON_SIZE + x) * 4) as usize;

            if dist > outer_r + 1.0 {
                continue;
            }

            let alpha = ((outer_r + 1.0 - dist).clamp(0.0, 1.0) * 255.0) as u8;
            let mut rgb = bg_color;

            if dist >= ring_inner - 0.8 && dist <= ring_outer + 0.8 {
                let mut angle = dy.atan2(dx) + std::f32::consts::FRAC_PI_2;
                if angle < 0.0 {
                    angle += std::f32::consts::TAU;
                }
                let target_ring = if is_error || angle <= sweep_limit {
                    ring_color
                } else {
                    track_color
                };

                // Smooth radial AA on inner and outer ring edges
                let inner_cov = ((dist - (ring_inner - 0.8)) / 1.2).clamp(0.0, 1.0);
                let outer_cov = (((ring_outer + 0.8) - dist) / 1.2).clamp(0.0, 1.0);
                let ring_cov = inner_cov.min(outer_cov);
                rgb = blend_rgb(bg_color, target_ring, ring_cov);
            }

            buf[idx] = rgb[0];
            buf[idx + 1] = rgb[1];
            buf[idx + 2] = rgb[2];
            buf[idx + 3] = alpha;
        }
    }

    let text_color = [248, 250, 252, 255];
    if is_error {
        draw_char_scaled(&mut buf, '!', 19, 22, 3, [252, 165, 165, 255]);
        draw_char_scaled(&mut buf, '!', 31, 22, 3, [252, 165, 165, 255]);
    } else if let Some(p) = pct_val {
        if p >= 100 {
            // Crisp 3-digit "100" at 2x scale (3*10 + 2*2 = 34px wide, centered inside 43px hole)
            draw_char_scaled(&mut buf, '1', 15, 25, 2, [167, 243, 208, 255]);
            draw_char_scaled(&mut buf, '0', 27, 25, 2, [167, 243, 208, 255]);
            draw_char_scaled(&mut buf, '0', 39, 25, 2, [167, 243, 208, 255]);
        } else if p >= 10 {
            let tens = ((p / 10) % 10) as u8;
            let ones = (p % 10) as u8;
            // Two bold digits at 3x scale? 2*15+3 = 33px wide, 21px tall -> super crisp!
            draw_char_scaled(&mut buf, (b'0' + tens) as char, 16, 22, 3, text_color);
            draw_char_scaled(&mut buf, (b'0' + ones) as char, 34, 22, 3, text_color);
        } else {
            let ones = (p % 10) as u8;
            draw_char_scaled(&mut buf, (b'0' + ones) as char, 25, 22, 3, text_color);
        }
    } else {
        draw_char_scaled(&mut buf, '-', 17, 22, 3, [148, 163, 184, 255]);
        draw_char_scaled(&mut buf, '-', 33, 22, 3, [148, 163, 184, 255]);
    }

    Image::new_owned(buf, ICON_SIZE, ICON_SIZE)
}
