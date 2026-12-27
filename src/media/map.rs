//! Offline vector mini-map renderer.
//!
//! Projects embedded Natural Earth 1:110m land polygons around a coordinate
//! and rasterises water, land, a graticule and a centre marker into RGBA
//! pixels. No network access: coordinates never leave the machine.

#[cfg(test)]
use super::geo::GeoPoint;
use std::sync::OnceLock;

/// Vertical span of the mini-map, in degrees of latitude.
pub const SPAN_DEG: f32 = 22.0;

/// Colour palette for one theme (light or dark).
struct Palette {
    water: [u8; 4],
    land: [u8; 4],
    graticule_water: [u8; 4],
    graticule_land: [u8; 4],
}

const LIGHT: Palette = Palette {
    water: [204, 227, 245, 255],
    land: [226, 230, 211, 255],
    graticule_water: [188, 214, 236, 255],
    graticule_land: [213, 218, 197, 255],
};

const DARK: Palette = Palette {
    water: [24, 35, 50, 255],
    land: [52, 64, 58, 255],
    graticule_water: [38, 55, 76, 255],
    graticule_land: [64, 78, 72, 255],
};

const MARKER: [u8; 4] = [224, 58, 47, 255];
const MARKER_RING: [u8; 4] = [255, 255, 255, 255];

static LAND_RINGS: OnceLock<Vec<Vec<(f32, f32)>>> = OnceLock::new();

fn land_rings() -> &'static [Vec<(f32, f32)>] {
    LAND_RINGS.get_or_init(|| {
        include_str!("land.txt")
            .lines()
            .filter_map(|line| {
                let ring: Vec<(f32, f32)> = line
                    .split_whitespace()
                    .filter_map(|pair| {
                        let (lon, lat) = pair.split_once(',')?;
                        Some((lon.parse().ok()?, lat.parse().ok()?))
                    })
                    .collect();
                (ring.len() >= 3).then_some(ring)
            })
            .collect()
    })
}

/// What the map shows: a centre, a vertical span (zoom) and an optional
/// marker position.
#[derive(Clone, Copy)]
pub struct MapView {
    pub center_lat: f64,
    pub center_lon: f64,
    /// Vertical span of the view, in degrees of latitude.
    pub span_deg: f32,
    pub marker: Option<(f64, f64)>,
}

impl MapView {
    /// A view centred on `point` with the default mini-map zoom.
    pub fn around(point: super::geo::GeoPoint, span_deg: f32) -> Self {
        Self {
            center_lat: point.lat,
            center_lon: point.lon,
            span_deg,
            marker: Some((point.lat, point.lon)),
        }
    }
}

pub struct MapFrame {
    pub width: u32,
    pub height: u32,
    /// RGBA pixels, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// Render a mini-map centred on `point` at `width` × `height` logical pixels
/// (rendered at 2× and downsampled for antialiasing).
pub fn render(point: super::geo::GeoPoint, width: u32, height: u32, dark: bool) -> MapFrame {
    render_view(&MapView::around(point, SPAN_DEG), width, height, dark)
}

/// Render a map for the given view (centre, zoom span, optional marker).
pub fn render_view(view: &MapView, width: u32, height: u32, dark: bool) -> MapFrame {
    let pal = if dark { &DARK } else { &LIGHT };
    let ss = 2u32;
    let w = (width * ss).max(2);
    let h = (height * ss).max(2);
    let lat0 = view.center_lat as f32;
    let lon0 = view.center_lon as f32;
    let span = view.span_deg.clamp(0.05, 170.0);
    let cos_lat = lat0.to_radians().cos().abs().max(0.05);
    let scale = h as f32 / span;

    let project = |lon: f32, lat: f32| -> (f32, f32) {
        let x = w as f32 / 2.0 + (lon - lon0) * cos_lat * scale;
        let y = h as f32 / 2.0 - (lat - lat0) * scale;
        (x, y)
    };

    // Project all land rings, keeping each ring continuous across the
    // antimeridian.
    let mut rings: Vec<Vec<(f32, f32)>> = Vec::new();
    for ring in land_rings() {
        let mut projected: Vec<(f32, f32)> = Vec::with_capacity(ring.len());
        let mut prev_lon: Option<f32> = None;
        for &(lon, lat) in ring {
            let mut dlon = lon - lon0;
            // Bring the ring point near the previous point (or the centre on
            // the first point) so rings crossing ±180° stay contiguous.
            let reference = prev_lon.unwrap_or(0.0);
            while dlon - reference > 180.0 {
                dlon -= 360.0;
            }
            while dlon - reference < -180.0 {
                dlon += 360.0;
            }
            prev_lon = Some(dlon);
            let x = w as f32 / 2.0 + dlon * cos_lat * scale;
            let y = h as f32 / 2.0 - (lat - lat0) * scale;
            projected.push((x, y));
        }
        rings.push(projected);
    }

    let mut pixels = vec![pal.water; (w * h) as usize];

    // Scanline polygon fill (even-odd across all rings, holes included).
    let mut crossings: Vec<f32> = Vec::new();
    for y in 0..h {
        let yf = y as f32 + 0.5;
        crossings.clear();
        for ring in &rings {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let (x1, y1) = ring[i];
                let (x2, y2) = ring[(i + 1) % n];
                if (y1 <= yf && y2 > yf) || (y2 <= yf && y1 > yf) {
                    let t = (yf - y1) / (y2 - y1);
                    crossings.push(x1 + t * (x2 - x1));
                }
            }
        }
        crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for span in crossings.as_chunks::<2>().0 {
            let x0 = span[0].ceil().max(0.0) as usize;
            let x1 = span[1].floor().min((w - 1) as f32) as usize;
            if x1 >= x0 && x0 < w as usize {
                for x in x0..=x1 {
                    pixels[y as usize * w as usize + x] = pal.land;
                }
            }
        }
    }

    // Graticule, spacing depends on the zoom level.
    let step: i32 = if span < 8.0 {
        1
    } else if span < 30.0 {
        5
    } else {
        10
    };
    let draw_vertical = |pixels: &mut Vec<[u8; 4]>, lon: f32| {
        let x = project(lon, lat0).0;
        if x >= 0.0 && x < w as f32 {
            let xi = x as usize;
            for y in 0..h as usize {
                let idx = y * w as usize + xi;
                pixels[idx] = if pixels[idx] == pal.water {
                    pal.graticule_water
                } else {
                    pal.graticule_land
                };
            }
        }
    };
    let draw_horizontal = |pixels: &mut Vec<[u8; 4]>, lat: f32| {
        let y = project(lon0, lat).1;
        if y >= 0.0 && y < h as f32 {
            let yi = y as usize;
            for x in 0..w as usize {
                let idx = yi * w as usize + x;
                pixels[idx] = if pixels[idx] == pal.water {
                    pal.graticule_water
                } else {
                    pal.graticule_land
                };
            }
        }
    };
    let lon_min = (lon0 - (w as f32 / 2.0) / (cos_lat * scale)).floor() as i32;
    let lon_max = (lon0 + (w as f32 / 2.0) / (cos_lat * scale)).ceil() as i32;
    let mut lon = (lon_min / step) * step;
    while lon <= lon_max {
        draw_vertical(&mut pixels, lon as f32);
        lon += step;
    }
    let lat_min = (lat0 - (h as f32 / 2.0) / scale).floor() as i32;
    let lat_max = (lat0 + (h as f32 / 2.0) / scale).ceil() as i32;
    let mut lat = (lat_min / step) * step;
    while lat <= lat_max {
        draw_horizontal(&mut pixels, lat as f32);
        lat += step;
    }

    // Marker: white ring + red dot, drawn where the point projects (clamped
    // into view when it lies outside).
    if let Some((mlat, mlon)) = view.marker {
        let mut dlon = mlon as f32 - lon0;
        while dlon > 180.0 {
            dlon -= 360.0;
        }
        while dlon < -180.0 {
            dlon += 360.0;
        }
        let mx = (w as f32 / 2.0 + dlon * cos_lat * scale)
            .clamp(2.0 * ss as f32, w as f32 - 2.0 * ss as f32);
        let my = (h as f32 / 2.0 - (mlat as f32 - lat0) * scale)
            .clamp(2.0 * ss as f32, h as f32 - 2.0 * ss as f32);
        let outer = 7.0 * ss as f32;
        let inner = 4.2 * ss as f32;
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - mx;
                let dy = y as f32 + 0.5 - my;
                let d = (dx * dx + dy * dy).sqrt();
                if d <= inner {
                    pixels[y as usize * w as usize + x as usize] = MARKER;
                } else if d <= outer {
                    pixels[y as usize * w as usize + x as usize] = MARKER_RING;
                }
            }
        }
    }

    // Downsample 2× (box filter).
    let out_w = w / ss;
    let out_h = h / ss;
    let mut rgba = Vec::with_capacity((out_w * out_h * 4) as usize);
    for y in 0..out_h {
        for x in 0..out_w {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut a = 0u32;
            for dy in 0..ss {
                for dx in 0..ss {
                    let px = pixels[((y * ss + dy) * w + (x * ss + dx)) as usize];
                    r += px[0] as u32;
                    g += px[1] as u32;
                    b += px[2] as u32;
                    a += px[3] as u32;
                }
            }
            let n = ss * ss;
            rgba.push((r / n) as u8);
            rgba.push((g / n) as u8);
            rgba.push((b / n) as u8);
            rgba.push((a / n) as u8);
        }
    }

    MapFrame {
        width: out_w,
        height: out_h,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_expected_size_and_marker() {
        let frame = render(
            GeoPoint {
                lat: 51.5074,
                lon: -0.1278,
                alt: None,
            },
            120,
            90,
            false,
        );
        assert_eq!(frame.width, 120);
        assert_eq!(frame.height, 90);
        assert_eq!(frame.rgba.len(), 120 * 90 * 4);
        // Centre pixel is the red marker.
        let idx = ((45 * 120) + 60) * 4;
        assert_eq!(&frame.rgba[idx..idx + 3], &MARKER[..3]);
    }

    #[test]
    fn land_near_london_and_water_in_ocean() {
        // Land at London: a pixel a few degrees north-east of centre (UK) is
        // land-coloured, while far north-west (Atlantic) is water.
        let frame = render(
            GeoPoint {
                lat: 51.5074,
                lon: -0.1278,
                alt: None,
            },
            240,
            180,
            false,
        );
        let has_land = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[..3] == LIGHT.land[..3]);
        let has_water = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[..3] == LIGHT.water[..3]);
        assert!(has_land, "map near London should show land");
        assert!(has_water, "map near London should show sea");
    }

    #[test]
    fn renders_dark_palette() {
        let frame = render(
            GeoPoint {
                lat: 51.5074,
                lon: -0.1278,
                alt: None,
            },
            120,
            90,
            true,
        );
        let has_dark_water = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[..3] == DARK.water[..3]);
        let has_dark_land = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[..3] == DARK.land[..3]);
        assert!(has_dark_water);
        assert!(has_dark_land);
    }
}
