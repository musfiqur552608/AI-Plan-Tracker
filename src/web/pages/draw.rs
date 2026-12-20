//! Everything that is drawn: icons, logos, rings and dials. All of it repeats what the text
//! beside it says, so screen readers skip it.

use crate::{brand::Brand, view::{Level, Row}};
use maud::{Html, html};
use std::f64::consts::PI;

pub fn icon(name: &str) -> Html {
    let paths: &[&str] = match name {
        "home" => &["M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"],
        "gauge" => &["M4 18a9 9 0 1 1 16 0", "m12 14 4-5"],
        "plug" => &["M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4"],
        "calendar" => &["M5.5 5h13a2 2 0 0 1 2 2v11.500a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", "M3.500 10h17M8 3v4M16 3v4"],
        "plus" => &["M12 5v14M5 12h14"],
        "refresh" => &["M20 11a8 8 0 0 0-14.500-4L3 9.500M4 13a8 8 0 0 0 14.500 4l2.500-2.500", "M3 4v5.500h5.500M21 20v-5.500h-5.500"],
        "pencil" => &["M4 20h4L19.500 8.500a2.800 2.800 0 0 0-4-4L4 16z", "m14 6 4 4"],
        "clock" => &["M12 3.500a8.500 8.500 0 1 0 0 17 8.500 8.500 0 0 0 0-17z", "M12 7.500V12l3 2"],
        "stop" => &["M12 3.500a8.500 8.500 0 1 0 0 17 8.500 8.500 0 0 0 0-17z", "m6 6 12 12"],
        "check" => &["m5 12.500 4.500 4.500L19 7.500"],
        "earlier" => &["m14.500 6-6 6 6 6"],
        "later" => &["m9.500 6 6 6-6 6"],
        "move" => &["M12 3v18M3 12h18", "m9 6 3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3"],
        "trend" => &["M21 17l-7.500-7.500-5 5L3 9", "M15 17h6v-6"],
        "sliders" => &["M21 4h-7M10 4H3M21 12h-9M8 12H3M21 20h-5M12 20H3M14 2v4M8 10v4M16 18v4"],
        "out" => &["M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"],
        _ => &[],
    };
    html! {
        svg.icon viewBox="0 0 24 24" aria-hidden="true" focusable="false" {
            @for path in paths { path d=(path) {} }
        }
    }
}

/// The service's mark, or the first letter of its name.
pub fn logo(brand: &Brand, name: &str) -> Html {
    html! {
        @if let Some(file) = brand.logo {
            img.logo src=(format!("/static/logos/{file}.svg")) alt="" width="28" height="28";
        } @else {
            span.logo.letter aria-hidden="true" { (name.chars().next().unwrap_or('?')) }
        }
    }
}

/// The colour of the nth ring. Beyond two, the pair repeats fainter.
fn ring_colour(brand: &Brand, index: usize) -> (&'static str, &'static str) {
    (brand.rings[index % 2], if index < 2 { "1" } else { "0.55" })
}

pub fn swatch(brand: &Brand, index: usize) -> Html {
    let (colour, opacity) = ring_colour(brand, index);
    html! {
        svg.swatch viewBox="0 0 12 12" aria-hidden="true" focusable="false" {
            rect width="12" height="12" rx="4" fill=(colour) opacity=(opacity) {}
        }
    }
}

/// More than this leaves no room for the number in the middle; the list beside it has them all.
pub const RINGS: usize = 3;

/// One ring per limit, the shortest limit outside. The coloured part is what is left.
pub fn rings(row: Option<&Row>, brand: &Brand, size: f64) -> Html {
    let cells: Vec<_> = row.iter().flat_map(|r| r.cells.values()).take(RINGS).collect();
    let stroke = size * match cells.len() { RINGS.. => 0.055, _ if size < 200.0 => 0.08, _ => 0.094 };
    let half = size / 2.0;
    html! {
        svg.rings viewBox=(format!("0 0 {size} {size}")) aria-hidden="true" focusable="false" {
            @if cells.is_empty() {
                circle.track cx=(half) cy=(half) r=(half - stroke / 2.0 - 1.0) stroke-width=(stroke) {}
            }
            @for (i, cell) in cells.iter().enumerate() {
                @let radius = half - stroke / 2.0 - 1.0 - i as f64 * (stroke * 1.22);
                @let (colour, opacity) = ring_colour(brand, i);
                circle.track.gone[cell.level == Level::Empty] cx=(half) cy=(half) r=(round(radius)) stroke-width=(round(stroke)) {}
                @if cell.pct > 0.0 && !cell.waiting {
                    (arc(half, half, radius, stroke, cell.pct / 100.0, colour, opacity))
                }
            }
        }
    }
}

fn arc(cx: f64, cy: f64, radius: f64, stroke: f64, share: f64, colour: &str, opacity: &str) -> Html {
    let around = 2.0 * PI * radius;
    // Round ends reach past the line by half its width, so the line itself is that much shorter.
    let (length, start) = if share >= 1.0 { (around, 0.0) } else { ((share * around - stroke).max(0.1), stroke / 2.0) };
    let turn = start / around * 360.0 - 90.0;
    html! {
        circle.arc cx=(cx) cy=(cy) r=(round(radius)) stroke=(colour) stroke-opacity=(opacity) stroke-width=(round(stroke))
            stroke-dasharray=(format!("{} {}", round(length), round(around + stroke)))
            transform=(format!("rotate({} {cx} {cy})", round(turn))) {}
    }
}

pub const DIAL: f64 = 251.327; // half a turn at radius 80

/// A half-circle dial. The script moves it while a test is running.
pub fn dial(id: &str, value: f64, end: f64) -> Html {
    let share = (value / end).clamp(0.0, 1.0);
    html! {
        svg.gauge viewBox="0 0 184 104" aria-hidden="true" focusable="false" {
            path.track d="M12 92a80 80 0 0 1 160 0" stroke-width="13" {}
            path class={ "arc " (id) } d="M12 92a80 80 0 0 1 160 0" stroke-width="13" data-dial=(id) data-end=(end)
                stroke-dasharray=(format!("{} 600", round(share * DIAL))) {}
        }
    }
}

fn round(n: f64) -> f64 {
    (n * 100.0).round() / 100.0
}
