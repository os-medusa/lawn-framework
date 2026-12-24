// SPDX-FileCopyrightText: 2026 Reion Wong <reionwong@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
use lawn_framework_pdf::{Document, Rect};
fn run() -> Option<()> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 3 {
        return None;
    }
    let e = args[2].to_str()?.parse::<u16>().ok()?;
    if !(1..=1024).contains(&e) {
        return None;
    }
    let doc = Document::open(&args[0]).ok()?;
    let s = doc.page_size(0);
    if s.is_empty() || !s.width.is_finite() || !s.height.is_finite() {
        return None;
    }
    let scale = f64::from(e) / s.width.max(s.height);
    let tile = Rect::new(
        0,
        0,
        1.max((s.width * scale).round() as i32),
        1.max((s.height * scale).round() as i32),
    );
    let bmp = doc.render(0, scale, tile, None);
    (!bmp.is_null() && bmp.save_png(&args[1])).then_some(())
}
fn main() -> std::process::ExitCode {
    if run().is_some() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
