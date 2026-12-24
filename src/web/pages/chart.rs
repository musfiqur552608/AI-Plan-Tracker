//! Line charts, drawn here as SVG. The readout under the pointer is added by app.js from the
//! numbers in `data-points`; without the script the chart still reads.

use crate::fmt;
use jiff::{SignedDuration, Span, Timestamp, tz::TimeZone};
use maud::{Html, html};
use serde_json::json;

/// Each chart is drawn twice; the page shows the one that fits its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Wide,
    Narrow,
}

struct Frame {
    width: f64,
    height: f64,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    /// A day label every so many days.
    every: i64,
}

impl Size {
    fn frame(self) -> Frame {
        match self {
            Size::Wide => Frame { width: 640.0, height: 260.0, x0: 44.0, x1: 632.0, y0: 16.0, y1: 226.0, every: 2 },
            Size::Narrow => Frame { width: 340.0, height: 230.0, x0: 38.0, x1: 332.0, y0: 16.0, y1: 196.0, every: 4 },
        }
    }

    fn class(self) -> &'static str {
        match self {
            Size::Wide => "plot wide",
            Size::Narrow => "plot narrow",
        }
    }
}

pub struct Series {
    pub name: String,
    /// Picks the colour in the stylesheet: claude, openai, gemini, extra, down, up.
    pub key: &'static str,
    pub points: Vec<(Timestamp, f64)>,
    /// Drawn dashed: where it is heading.
    pub ahead: Vec<(Timestamp, f64)>,
}

pub struct Chart {
    /// What the chart says, for screen readers.
    pub label: String,
    pub from: Timestamp,
    pub to: Timestamp,
    pub top: f64,
    /// "%" or " Mbps".
    pub unit: &'static str,
    pub series: Vec<Series>,
    /// Marks this moment with a line, and each series with a dot there.
    pub now: Option<Timestamp>,
    /// A dot for every point, as for speed tests, instead of one at the end.
    pub dot_every_point: bool,
}

pub fn place(chart: &Chart, size: Size, at: Timestamp, value: f64) -> (f64, f64) {
    let f = size.frame();
    let span = chart.from.duration_until(chart.to).as_secs_f64();
    let share = if span > 0.0 { (chart.from.duration_until(at).as_secs_f64() / span).clamp(0.0, 1.0) } else { 1.0 };
    let height = if chart.top > 0.0 { value.clamp(0.0, chart.top) / chart.top } else { 0.0 };
    (f.x0 + share * (f.x1 - f.x0), f.y1 - height * (f.y1 - f.y0))
}

/// The smallest plain number at or above `max`, for the top of a speed chart.
pub fn round_top(max: f64) -> f64 {
    [50.0, 100.0, 200.0, 500.0, 1000.0, 2500.0].into_iter().find(|top| max <= *top).unwrap_or(2500.0)
}

/// Both sizes of the chart; the stylesheet shows one.
pub fn plot(chart: &Chart, tz: &TimeZone) -> Html {
    html! { (line_chart(chart, Size::Wide, tz)) (line_chart(chart, Size::Narrow, tz)) }
}

/// Each series' name and latest value. One series needs no legend: the title names it.
pub fn legend(chart: &Chart) -> Html {
    html! {
        @if chart.series.len() > 1 {
            ul.legend {
                @for s in &chart.series {
                    li { span class={ "key " (s.key) } {} (s.name) @if let Some((_, v)) = s.points.last() { " " b { (value(chart, *v)) } } }
                }
            }
        }
    }
}

fn value(chart: &Chart, v: f64) -> String {
    if chart.unit == "%" { fmt::percent(v) } else { format!("{v:.1}{}", chart.unit) }
}

fn line_chart(chart: &Chart, size: Size, tz: &TimeZone) -> Html {
    let f = size.frame();
    let at = |t: Timestamp, v: f64| place(chart, size, t, v);
    let line = |points: &[(Timestamp, f64)]| points.iter().map(|(t, v)| at(*t, *v)).map(|(x, y)| format!("{x:.1},{y:.1}")).collect::<Vec<_>>().join(" ");
    let axis = |v: f64| if chart.unit == "%" { format!("{v}%") } else { format!("{v}") };
    html! {
        div class=(size.class()) {
            svg.chart viewBox=(format!("0 0 {} {}", f.width, f.height)) tabindex="0" role="img" aria-label=(chart.label) data-points=(readout(chart, size, tz)) {
                @for v in [0.0, chart.top / 2.0, chart.top] {
                    @let (_, y) = at(chart.from, v);
                    line.grid x1=(f.x0) x2=(f.x1) y1=(y) y2=(y) {}
                    text.axis x=(f.x0 - 8.0) y=(y + 4.0) text-anchor="end" { (axis(v)) }
                }
                @for (t, label) in days(chart, f.every, tz) {
                    text.axis x=(format!("{:.1}", at(t, 0.0).0)) y=(f.height - 8.0) text-anchor="middle" { (label) }
                }
                @if let Some(now) = chart.now {
                    @let (x, _) = at(now, 0.0);
                    line.now x1=(format!("{x:.1}")) x2=(format!("{x:.1}")) y1=(f.y0 - 4.0) y2=(f.y1) {}
                    text.now-label x=(format!("{:.1}", x + 10.0)) y=(f.y0 + 8.0) { "এখন" }
                }
                @for s in &chart.series {
                    polyline class={ "line " (s.key) } points=(line(&s.points)) {}
                    @if s.ahead.len() > 1 { polyline class={ "ahead " (s.key) } points=(line(&s.ahead)) {} }
                }
                @for s in &chart.series {
                    @let dots = if chart.dot_every_point { &s.points[..] } else { &s.points[s.points.len().saturating_sub(1)..] };
                    @for (t, v) in dots {
                        @let (x, y) = at(*t, *v);
                        circle class={ "dot " (s.key) } cx=(format!("{x:.1}")) cy=(format!("{y:.1}")) r=(if chart.dot_every_point { 4 } else { 5 }) {}
                    }
                }
                line.rule x1="0" x2="0" y1=(f.y0) y2=(f.y1) {}
            }
            div.readout aria-hidden="true" {}
        }
    }
}

/// Local midnights inside the chart, every `every` days. The first, and the first of a month, name the month.
fn days(chart: &Chart, every: i64, tz: &TimeZone) -> Vec<(Timestamp, String)> {
    let first = chart.from.to_zoned_datetime(tz.clone()).date();
    (0..)
        .map_while(|n| first.checked_add(Span::new().days(n)).ok())
        .filter_map(|date| tz.to_timestamp(date.to_datetime(jiff::civil::Time::midnight())).ok().map(|t| (date, t)))
        .skip_while(|(_, t)| *t < chart.from)
        .take_while(|(_, t)| *t <= chart.to)
        .step_by(every as usize)
        .enumerate()
        .map(|(i, (date, t))| (t, if i == 0 || date.day() == 1 { fmt::date_short(date) } else { fmt::bn(date.day().into()) }))
        .collect()
}

/// The numbers app.js shows under the pointer: hours since `from`, and a label for each moment.
fn readout(chart: &Chart, size: Size, tz: &TimeZone) -> String {
    let f = size.frame();
    let hours = |t: Timestamp| (chart.from.duration_until(t).as_secs_f64() / 3_600.0 * 100.0).round() / 100.0;
    let mut stops: Vec<(Timestamp, bool)> = chart.series.iter().flat_map(|s| s.points.iter().map(|p| (p.0, false)).chain(s.ahead.iter().skip(1).map(|p| (p.0, true)))).collect();
    stops.sort_by_key(|(t, _)| *t);
    stops.dedup_by_key(|(t, _)| *t);
    let label = |t: Timestamp, ahead: bool| {
        let local = t.to_zoned_datetime(tz.clone());
        let when = if chart.now.is_some_and(|now| now.duration_until(t).abs() < SignedDuration::from_mins(1)) {
            format!("এখন, {}", fmt::clock(t, tz))
        } else {
            format!("{}, {}", fmt::date_short(local.date()), fmt::clock(t, tz))
        };
        if ahead { when + " (এই হারে)" } else { when }
    };
    let snap = if chart.dot_every_point { 0.05 } else { 3.0 };
    json!({
        "width": f.width, "x0": f.x0, "x1": f.x1, "from": 0.0, "to": hours(chart.to), "unit": chart.unit, "snap": snap,
        "stops": stops.iter().map(|(t, ahead)| json!([hours(*t), label(*t, *ahead)])).collect::<Vec<_>>(),
        "series": chart.series.iter().map(|s| json!({
            "name": s.name, "key": s.key,
            "points": s.points.iter().chain(s.ahead.iter().skip(1)).map(|(t, v)| json!([hours(*t), (v * 10.0).round() / 10.0])).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
    .to_string()
}

/// Keeps a point at most every `gap`, plus both sides of every rise, so a reset still shows as a
/// straight climb. The first and last points always stay.
pub fn thin(points: &[(Timestamp, f64)], gap: SignedDuration) -> Vec<(Timestamp, f64)> {
    let mut kept: Vec<(Timestamp, f64)> = Vec::new();
    for (i, point) in points.iter().enumerate() {
        let before = i.checked_sub(1).map(|b| points[b]);
        let rose = before.is_some_and(|b| point.1 > b.1 + 1.0);
        if rose {
            if let Some(low) = before.filter(|low| kept.last() != Some(low)) {
                kept.push(low);
            }
            kept.push(*point);
        } else if i + 1 == points.len() || kept.last().is_none_or(|last| last.0.duration_until(point.0) >= gap) {
            kept.push(*point);
        }
    }
    kept
}
