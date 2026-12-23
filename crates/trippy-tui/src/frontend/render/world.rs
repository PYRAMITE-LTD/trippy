use crate::frontend::tui_app::TuiApp;
use crate::t;
use itertools::Itertools;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Margin, Rect};
use ratatui::prelude::Line;
use ratatui::style::{Color, Style};
use ratatui::symbols::Marker;
use ratatui::text::Span;
use ratatui::widgets::canvas::{Canvas, Circle, Context, Map, MapResolution, Rectangle};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use std::collections::HashMap;
use trippy_core::Hop;

/// Render the `GeoIp` map.
pub fn render(f: &mut Frame<'_>, app: &TuiApp, rect: Rect) {
    let entries = build_map_entries(app);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(MAP_LAYOUT)
        .split(rect);
    let info_rect = chunks[1].inner(Margin {
        vertical: 0,
        horizontal: 16,
    });
    render_map_canvas(f, app, rect, &entries);
    render_map_info_panel(f, app, info_rect, &entries);
}

/// Render the map canvas.
fn render_map_canvas(f: &mut Frame<'_>, app: &TuiApp, rect: Rect, entries: &[MapEntry]) {
    let theme = app.tui_config.theme;
    let map = Canvas::default()
        .background_color(app.tui_config.theme.bg)
        .block(
            Block::default()
                .title(Line::raw(t!("title_map")))
                .borders(Borders::ALL)
                .border_style(Style::default().fg(app.tui_config.theme.border))
                .style(
                    Style::default()
                        .bg(app.tui_config.theme.bg)
                        .fg(app.tui_config.theme.text),
                ),
        )
        .paint(|ctx| {
            render_map_canvas_world(ctx, theme.map_world);
            ctx.layer();
            let mut averages = [None; 256];
            for hop in app.tracer_data().hops_for_flow(app.selected_flow) {
                if hop.total_recv() > 0 {
                    averages[usize::from(hop.ttl())] = Some(hop.avg_ms());
                }
            }
            let segments = route_segments(entries, app.tui_config.privacy_max_ttl, &averages);
            for ((x1, y1), (x2, y2), color) in segments {
                ctx.draw(&ratatui::widgets::canvas::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    color,
                });
            }
            ctx.layer();
            for entry in entries {
                let any_show = entry
                    .hops
                    .iter()
                    .any(|hop| Some(*hop) > app.tui_config.privacy_max_ttl);
                if any_show {
                    render_map_canvas_pin(ctx, entry);
                    render_map_canvas_radius(ctx, entry, theme.map_radius);
                    render_map_canvas_selected(
                        ctx,
                        entry,
                        app.selected_hop_or_target(),
                        theme.map_selected,
                    );
                }
            }
        })
        .marker(Marker::Braille)
        .x_bounds([-180.0, 180.0])
        .y_bounds([-90.0, 90.0]);
    f.render_widget(Clear, rect);
    f.render_widget(map, rect);
}

/// Render the map canvas world.
fn render_map_canvas_world(ctx: &mut Context<'_>, color: Color) {
    ctx.draw(&Map {
        color,
        resolution: MapResolution::High,
    });
}

/// Render the map canvas pin.
fn render_map_canvas_pin(ctx: &mut Context<'_>, entry: &MapEntry) {
    let MapEntry {
        latitude,
        longitude,
        ..
    } = entry;
    ctx.print(*longitude, *latitude, Span::styled("📍", Style::default()));
}

/// Render the map canvas accuracy radius circle.
fn render_map_canvas_radius(ctx: &mut Context<'_>, entry: &MapEntry, color: Color) {
    let MapEntry {
        latitude,
        longitude,
        radius,
        ..
    } = entry;
    let radius_degrees = f64::from(*radius) / 110_f64;
    if radius_degrees > 2_f64 {
        let circle_widget = Circle {
            x: *longitude,
            y: *latitude,
            radius: radius_degrees,
            color,
        };
        ctx.draw(&circle_widget);
    }
}

/// Render the map canvas selected item box.
fn render_map_canvas_selected(
    ctx: &mut Context<'_>,
    entry: &MapEntry,
    selected_hop: &Hop,
    color: Color,
) {
    let MapEntry {
        latitude,
        longitude,
        hops,
        ..
    } = entry;
    if hops.contains(&selected_hop.ttl()) {
        ctx.draw(&Rectangle {
            x: longitude - 5.0_f64,
            y: latitude - 5.0_f64,
            width: 10.0_f64,
            height: 10.0_f64,
            color,
        });
    }
}

/// Render the map info panel.
fn render_map_info_panel(f: &mut Frame<'_>, app: &TuiApp, rect: Rect, entries: &[MapEntry]) {
    let theme = app.tui_config.theme;
    let selected_hop = app.selected_hop_or_target();
    let locations = entries
        .iter()
        .filter_map(|entry| {
            if entry.hops.contains(&selected_hop.ttl()) {
                Some(format!("{} [{}]", entry.long_name, entry.location))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let info = if app.tui_config.privacy_max_ttl >= Some(selected_hop.ttl()) {
        format!("**{}**", t!("hidden"))
    } else {
        match locations.as_slice() {
            _ if app.tui_config.geoip_mmdb_file.is_none() => t!("geoip_not_enabled").to_string(),
            [] if selected_hop.addr_count() > 0 => format!(
                "{} {} ({})",
                t!("geoip_no_data_for_hop"),
                selected_hop.ttl(),
                selected_hop.addrs().join(", ")
            ),
            [] => format!("{} {}", t!("geoip_no_data_for_hop"), selected_hop.ttl()),
            [loc] => loc.clone(),
            _ => format!(
                "{} {}",
                t!("geoip_multiple_data_for_hop"),
                selected_hop.ttl()
            ),
        }
    };
    let info_panel = Paragraph::new(info)
        .block(
            Block::default()
                .title(format!("{} {}", t!("hop"), selected_hop.ttl()))
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme.map_info_panel_border))
                .style(
                    Style::default()
                        .bg(theme.map_info_panel_bg)
                        .fg(theme.map_info_panel_text),
                ),
        )
        .alignment(Alignment::Left);
    f.render_widget(Clear, rect);
    f.render_widget(info_panel, rect);
}

/// An entry to render on the map.
struct MapEntry {
    long_name: String,
    location: String,
    latitude: f64,
    longitude: f64,
    radius: u16,
    hops: Vec<u8>,
}

/// Build a vec of `MapEntry` for all hops.
///
/// Each entry represent a single `GeoIp` location, which may be associated with multiple hops.
fn build_map_entries(app: &TuiApp) -> Vec<MapEntry> {
    let mut geo_map: HashMap<String, MapEntry> = HashMap::new();
    for hop in app.tracer_data().hops_for_flow(app.selected_flow) {
        for addr in hop.addrs() {
            if let Some(geo) = app.geoip_lookup.lookup(*addr).unwrap_or_default()
                && let Some((latitude, longitude, radius)) = geo.coordinates()
            {
                let entry = geo_map.entry(geo.long_name()).or_insert_with(|| MapEntry {
                    long_name: geo.long_name(),
                    location: format!("{latitude}, {longitude} ~{radius}{}", t!("kilometer")),
                    latitude,
                    longitude,
                    radius,
                    hops: vec![],
                });
                entry.hops.push(hop.ttl());
            }
        }
    }
    geo_map.into_values().collect_vec()
}

const MAP_LAYOUT: [Constraint; 3] = [
    Constraint::Min(1),
    Constraint::Length(3),
    Constraint::Length(1),
];

type Point = (f64, f64);

/// The change in mean RTT is an estimate across the two mapped endpoints.
fn latency_color(from: Option<f64>, to: Option<f64>) -> Color {
    match from.zip(to).map(|(a, b)| b - a) {
        Some(ms) if ms.is_finite() && ms > 50.0 => Color::LightRed,
        Some(ms) if (10.0..=50.0).contains(&ms) => Color::Yellow,
        Some(ms) if ms.is_finite() && ms < 10.0 => Color::LightGreen,
        _ => Color::Cyan,
    }
}

/// Reconstruct TTL order from the location groups. Break at ambiguous
/// multipath hops, since the addresses alone cannot identify a branch.
fn route_segments(
    entries: &[MapEntry],
    hidden: Option<u8>,
    averages: &[Option<f64>; 256],
) -> Vec<(Point, Point, Color)> {
    let mut hops = std::collections::BTreeMap::new();
    for entry in entries {
        let point = (entry.longitude, entry.latitude);
        for &ttl in &entry.hops {
            if Some(ttl) > hidden {
                let slot = hops.entry(ttl).or_insert(Some(point));
                if *slot != Some(point) {
                    *slot = None;
                }
            }
        }
    }
    let mut lines = Vec::new();
    for ((a, from), (b, to)) in hops.into_iter().tuple_windows() {
        if let (Some((x, y)), Some((u, v))) = (from, to) {
            let color = latency_color(averages[usize::from(a)], averages[usize::from(b)]);
            let dx = u - x;
            if dx.abs() > 180.0 {
                // Split at the date line to avoid crossing the entire map.
                let edge = -180.0 * dx.signum();
                let width = 2.0_f64.mul_add(edge, dx);
                if width.abs() > f64::EPSILON {
                    let lat = (v - y).mul_add((edge - x) / width, y);
                    lines.push(((x, y), (edge, lat), color));
                    lines.push(((-edge, lat), (u, v), color));
                } else if (y - v).abs() > f64::EPSILON {
                    lines.push(((x, y), (x, v), color));
                }
            } else if (x, y) != (u, v) {
                lines.push(((x, y), (u, v), color));
            }
        }
    }
    lines
}

#[cfg(test)]
mod route_tests {
    use super::*;

    fn pin(longitude: f64, hops: &[u8]) -> MapEntry {
        MapEntry {
            longitude,
            latitude: 0.0,
            hops: hops.to_vec(),
            radius: 0,
            location: String::new(),
            long_name: String::new(),
        }
    }

    #[test]
    fn route_order_gaps_and_privacy() {
        let pins = [pin(20., &[4]), pin(10., &[1, 2, 5])];
        let a = (10., 0.);
        let b = (20., 0.);
        let mut avg = [None; 256];
        avg[2] = Some(5.0);
        avg[4] = Some(70.0);
        avg[5] = Some(80.0);
        assert_eq!(
            route_segments(&pins, None, &avg),
            vec![(a, b, Color::LightRed), (b, a, Color::Yellow)]
        );
        assert_eq!(
            route_segments(&pins, Some(2), &avg),
            vec![(b, a, Color::Yellow)]
        );
    }

    #[test]
    fn thresholds_and_missing_samples() {
        let color = |ms| latency_color(Some(0.0), Some(ms));
        assert_eq!(color(-1.0), Color::LightGreen);
        assert_eq!(color(9.99), Color::LightGreen);
        assert_eq!(color(10.0), Color::Yellow);
        assert_eq!(color(50.0), Color::Yellow);
        assert_eq!(color(50.01), Color::LightRed);
        assert_eq!(latency_color(None, Some(1.0)), Color::Cyan);
    }

    #[test]
    fn ambiguous_hop_breaks_path() {
        let pins = [pin(10., &[1, 2]), pin(20., &[2, 3])];
        assert_eq!(route_segments(&pins, None, &[None; 256]), Vec::new());
    }

    #[test]
    fn crosses_date_line() {
        let pins = [pin(170., &[1]), pin(-170., &[2])];
        assert_eq!(
            route_segments(&pins, None, &[None; 256]),
            vec![
                ((170., 0.), (180., 0.), Color::Cyan),
                ((-180., 0.), (-170., 0.), Color::Cyan),
            ]
        );
    }
}
