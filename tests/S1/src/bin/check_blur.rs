//! S1 blur contrast check in Rust (uses gdk_pixbuf from gtk4).
//!
//! Compares pixel contrast (standard deviation of red channel) in:
//! - INSIDE: bottom 48px (the bar region)
//! - OUTSIDE: 48px band immediately above the bar (sharp checkerboard)

use std::process::ExitCode;

fn stddev(vals: &[u8]) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    let n = vals.len() as f64;
    let mean = vals.iter().map(|&v| f64::from(v)).sum::<f64>() / n;
    let var = vals
        .iter()
        .map(|&v| {
            let d = f64::from(v) - mean;
            d * d
        })
        .sum::<f64>()
        / n;
    var.sqrt()
}

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Usage: zohara-s1-check <screenshot.png>");
        return ExitCode::FAILURE;
    };

    let pixbuf = match gtk4::gdk_pixbuf::Pixbuf::from_file(&path) {
        Ok(p) => p,
        Err(err) => {
            eprintln!("FAIL: could not load screenshot {path}: {err}");
            return ExitCode::FAILURE;
        }
    };

    let width = pixbuf.width() as usize;
    let height = pixbuf.height() as usize;
    let n_channels = pixbuf.n_channels() as usize;
    let rowstride = pixbuf.rowstride() as usize;
    let pixels = unsafe_free_read_pixels(&pixbuf);

    let bar_height = 48usize;
    if height < bar_height * 2 {
        eprintln!("FAIL: screenshot too small ({height}px tall)");
        return ExitCode::FAILURE;
    }

    let mut inside_r = Vec::with_capacity(width * bar_height);
    let mut outside_r = Vec::with_capacity(width * bar_height);

    for y in (height - bar_height)..height {
        let row_start = y * rowstride;
        for x in 0..width {
            inside_r.push(pixels[row_start + x * n_channels]);
        }
    }

    for y in (height - bar_height * 2)..(height - bar_height) {
        let row_start = y * rowstride;
        for x in 0..width {
            outside_r.push(pixels[row_start + x * n_channels]);
        }
    }

    let std_in = stddev(&inside_r);
    let std_out = stddev(&outside_r);

    println!("[S1] std_dev outside (sharp checkerboard): {std_out:.1}");
    println!("[S1] std_dev inside  (blurred bar region): {std_in:.1}");

    if std_out < 50.0 {
        eprintln!("FAIL: outside region is not a sharp checkerboard (std_out={std_out:.1} < 50.0)");
        return ExitCode::FAILURE;
    }

    let threshold = std_out * 0.80;
    if std_in < threshold {
        println!(
            "[S1] PASS: contrast inside bar ({std_in:.1}) < {threshold:.1} (80% of {std_out:.1})"
        );
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "[S1] FAIL: contrast inside bar ({std_in:.1}) is not reduced enough (need < {threshold:.1})"
        );
        ExitCode::FAILURE
    }
}

fn unsafe_free_read_pixels(pixbuf: &gtk4::gdk_pixbuf::Pixbuf) -> Vec<u8> {
    pixbuf.read_pixel_bytes().to_vec()
}

