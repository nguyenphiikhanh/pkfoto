// Portrait face/skin region estimation and trait boundary for future ONNX face detectors.
// Pure Rust, bounded memory and fast on downsampled RGBA frames.

#[derive(Debug, Clone, PartialEq)]
pub struct FaceRegion {
    /// Normalized coordinates in [0.0, 1.0] relative to full uncropped image dimensions.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub confidence: f32,
}

/// Trait implemented by both the built-in heuristic estimator and future ONNX face detectors.
pub trait FaceDetector: Send + Sync {
    fn detect(&self, rgba: &[u8], width: u32, height: u32) -> Result<Vec<FaceRegion>, String>;
}

pub struct HeuristicPortraitDetector;

impl FaceDetector for HeuristicPortraitDetector {
    fn detect(&self, rgba: &[u8], width: u32, height: u32) -> Result<Vec<FaceRegion>, String> {
        detect_portrait_regions(rgba, width, height)
    }
}

#[inline]
fn is_skin_pixel(r: u8, g: u8, b: u8, a: u8) -> bool {
    if a < 128 {
        return false;
    }
    let rf = r as f32;
    let gf = g as f32;
    let bf = b as f32;
    // Standard YCbCr skin-tone chrominance bounds combined with RGB dominance check.
    let y = 0.299 * rf + 0.587 * gf + 0.114 * bf;
    let cb = 128.0 - 0.168736 * rf - 0.331264 * gf + 0.5 * bf;
    let cr = 128.0 + 0.5 * rf - 0.418688 * gf - 0.081312 * bf;
    y > 55.0
        && (77.0..=127.0).contains(&cb)
        && (133.0..=173.0).contains(&cr)
        && r > g
        && r > b
        && (r as i16 - g as i16) >= 10
}

/// Estimate normalized portrait/face regions on an RGBA8 image using downsampled YCbCr skin
/// connected components. Returns up to 8 regions sorted by prominence.
pub fn detect_portrait_regions(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<FaceRegion>, String> {
    if width == 0 || height == 0 {
        return Err("Invalid image dimensions".into());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("Image dimensions overflow")?;
    if rgba.len() < expected {
        return Err("RGBA buffer too small".into());
    }

    // Downsample to <= 160px on the longest edge for sub-5ms analysis.
    let max_dim = width.max(height);
    let scale = (max_dim as f32 / 160.0).max(1.0);
    let gw = ((width as f32 / scale).round() as usize).clamp(1, 160);
    let gh = ((height as f32 / scale).round() as usize).clamp(1, 160);

    let mut mask = vec![false; gw * gh];
    for gy in 0..gh {
        let sy = (((gy as f32 + 0.5) * height as f32 / gh as f32) as u32).min(height - 1) as usize;
        for gx in 0..gw {
            let sx = (((gx as f32 + 0.5) * width as f32 / gw as f32) as u32).min(width - 1) as usize;
            let idx = (sy * width as usize + sx) * 4;
            mask[gy * gw + gx] = is_skin_pixel(rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]);
        }
    }

    let mut visited = vec![false; gw * gh];
    let mut stack = Vec::new();
    let total_grid = (gw * gh) as f32;
    let min_pixels = ((total_grid * 0.008) as usize).max(6);
    let mut regions = Vec::new();

    for start_y in 0..gh {
        for start_x in 0..gw {
            let start = start_y * gw + start_x;
            if !mask[start] || visited[start] {
                continue;
            }
            visited[start] = true;
            stack.push((start_x, start_y));
            let (mut min_x, mut max_x) = (start_x, start_x);
            let (mut min_y, mut max_y) = (start_y, start_y);
            let mut count = 0usize;

            while let Some((cx, cy)) = stack.pop() {
                count += 1;
                if cx < min_x {
                    min_x = cx;
                }
                if cx > max_x {
                    max_x = cx;
                }
                if cy < min_y {
                    min_y = cy;
                }
                if cy > max_y {
                    max_y = cy;
                }
                for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    let nx = cx as isize + dx;
                    let ny = cy as isize + dy;
                    if nx >= 0 && ny >= 0 && (nx as usize) < gw && (ny as usize) < gh {
                        let nidx = ny as usize * gw + nx as usize;
                        if mask[nidx] && !visited[nidx] {
                            visited[nidx] = true;
                            stack.push((nx as usize, ny as usize));
                        }
                    }
                }
            }

            if count < min_pixels {
                continue;
            }
            let bw = (max_x - min_x + 1) as f32;
            let bh = (max_y - min_y + 1) as f32;
            let aspect = bw / bh;
            // Reject extreme thin stripes unlikely to be a face or portrait subject.
            if !(0.35..=2.5).contains(&aspect) {
                continue;
            }
            let fill_ratio = count as f32 / (bw * bh);
            if fill_ratio < 0.25 {
                continue;
            }
            // Add slight padding so the ellipse covers jawline and forehead cleanly.
            let pad_x = bw * 0.08;
            let pad_y = bh * 0.10;
            let x0 = ((min_x as f32 - pad_x) / gw as f32).clamp(0.0, 1.0);
            let y0 = ((min_y as f32 - pad_y) / gh as f32).clamp(0.0, 1.0);
            let x1 = ((max_x as f32 + 1.0 + pad_x) / gw as f32).clamp(0.0, 1.0);
            let y1 = ((max_y as f32 + 1.0 + pad_y) / gh as f32).clamp(0.0, 1.0);
            let area_ratio = count as f32 / total_grid;
            let confidence = (0.45 + fill_ratio * 0.35 + (area_ratio * 2.0).min(0.20)).min(0.95);
            regions.push(FaceRegion {
                x: x0,
                y: y0,
                w: (x1 - x0).max(0.01),
                h: (y1 - y0).max(0.01),
                confidence,
            });
        }
    }

    regions.sort_by(|a, b| {
        (b.w * b.h * b.confidence)
            .partial_cmp(&(a.w * a.h * a.confidence))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    regions.truncate(8);
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_skin_ellipse_and_ignores_non_skin_landscape() {
        let (w, h) = (120u32, 120u32);
        // Plain blue sky / green grass landscape -> no face regions.
        let mut landscape = vec![0u8; (w * h * 4) as usize];
        for i in (0..landscape.len()).step_by(4) {
            landscape[i] = 70;
            landscape[i + 1] = 140;
            landscape[i + 2] = 210;
            landscape[i + 3] = 255;
        }
        assert!(detect_portrait_regions(&landscape, w, h).unwrap().is_empty());

        // Draw a skin-toned portrait oval centered at (60, 50), radii (20, 26).
        let mut portrait = landscape;
        for y in 0..h {
            for x in 0..w {
                let dx = (x as f32 - 60.0) / 20.0;
                let dy = (y as f32 - 50.0) / 26.0;
                if dx * dx + dy * dy <= 1.0 {
                    let i = ((y * w + x) * 4) as usize;
                    portrait[i] = 210;
                    portrait[i + 1] = 160;
                    portrait[i + 2] = 130;
                    portrait[i + 3] = 255;
                }
            }
        }
        let faces = detect_portrait_regions(&portrait, w, h).unwrap();
        assert_eq!(faces.len(), 1);
        let f = &faces[0];
        let cx = f.x + f.w / 2.0;
        let cy = f.y + f.h / 2.0;
        assert!((cx - 0.5).abs() < 0.08);
        assert!((cy - (50.0 / 120.0)).abs() < 0.08);
        assert!(f.confidence >= 0.7);
    }
}
