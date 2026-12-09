use image::{ImageReader, Pixel};
use std::path::Path;

pub fn extract_dominant_color_lab(path: &Path) -> Result<[f32; 3], String> {
    let img = ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;

    // Downsample a 64x64 per velocità
    let small = img.resize_exact(64, 64, image::imageops::FilterType::Triangle);
    let rgb = small.to_rgb8();

    let mut r_sum: u64 = 0;
    let mut g_sum: u64 = 0;
    let mut b_sum: u64 = 0;
    let n = (64 * 64) as u64;

    for px in rgb.pixels() {
        let ch = px.channels();
        r_sum += ch[0] as u64;
        g_sum += ch[1] as u64;
        b_sum += ch[2] as u64;
    }

    let r = r_sum as f32 / n as f32;
    let g = g_sum as f32 / n as f32;
    let b = b_sum as f32 / n as f32;

    // Conversione RGB -> LAB (D65) semplificata
    let lab = rgb_to_lab(r / 255.0, g / 255.0, b / 255.0);
    Ok(lab)
}

fn rgb_to_lab(r: f32, g: f32, b: f32) -> [f32; 3] {
    // sRGB -> linear
    let r = if r > 0.04045 {
        ((r + 0.055) / 1.055).powf(2.4)
    } else {
        r / 12.92
    };
    let g = if g > 0.04045 {
        ((g + 0.055) / 1.055).powf(2.4)
    } else {
        g / 12.92
    };
    let b = if b > 0.04045 {
        ((b + 0.055) / 1.055).powf(2.4)
    } else {
        b / 12.92
    };

    // linear RGB -> XYZ (D65)
    let x = (r * 0.4124564 + g * 0.3575761 + b * 0.1804375) / 0.95047;
    let y = (r * 0.2126729 + g * 0.7151522 + b * 0.0721750) / 1.00000;
    let z = (r * 0.0193339 + g * 0.1191920 + b * 0.9503041) / 1.08883;

    let f = |t: f32| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            (7.787 * t) + (16.0 / 116.0)
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);

    [(116.0 * fy) - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}
