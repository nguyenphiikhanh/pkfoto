// Pure-Rust studio portrait retouching engine guided by AI landmarks,
// 19-class semantic face parsing and hair-strand portrait alpha matting.

use crate::portrait::FaceRegion;

#[derive(Debug, Clone, PartialEq)]
pub struct LiquifyStroke {
    pub from_x: f32,
    pub from_y: f32,
    pub to_x: f32,
    pub to_y: f32,
    pub radius: f32,
    pub strength: f32,
}

#[derive(Debug, Clone, Default)]
pub struct PortraitAnalysis {
    pub face: Option<FaceRegion>,
    pub landmarks: Vec<[f32; 2]>,
    pub matte_w: u32,
    pub matte_h: u32,
    pub matte: Vec<u8>,
    pub parse_w: u32,
    pub parse_h: u32,
    pub parse_classes: Vec<u8>,
    /// Normalized [x, y, w, h] region covered by `parse_classes`.
    pub parse_crop: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct RetouchParams {
    // Skin & Blemish
    pub blemish: f32,
    pub skin_smooth: f32,
    pub skin_whiten: f32,
    pub dark_circles: f32,
    pub contour_3d: f32,
    pub sharpen: f32,
    // Face Reshape
    pub face_slim: f32,
    pub chin_length: f32,
    pub eye_enlarge: f32,
    pub nose_slim: f32,
    pub mouth_smile: f32,
    pub forehead: f32,
    // Teeth, Eyes, Hair & Makeup
    pub teeth_whiten: f32,
    pub eye_brighten: f32,
    pub lip_intensity: f32,
    pub lip_color: String,
    pub blush: f32,
    pub brow_enhance: f32,
    pub hair_polish: f32,
    // Background
    pub bg_blur: f32,
    pub bg_clean: f32,
    pub bg_mode: String,
    // Clothing
    pub cloth_smooth: f32,
    // Manual Liquify
    pub liquify: Vec<LiquifyStroke>,
    // Lens Vignette
    pub vignette: f32,
    // Optional explicit user ellipse mask (normalized [x, y, w, h])
    pub mask: Option<[f32; 4]>,
    // Optional split compare column (0..1, 0 = full frame)
    pub split_x: f32,
}

impl Default for RetouchParams {
    fn default() -> Self {
        Self {
            blemish: 0.0,
            skin_smooth: 0.0,
            skin_whiten: 0.0,
            dark_circles: 0.0,
            contour_3d: 0.0,
            sharpen: 0.0,
            face_slim: 0.0,
            chin_length: 0.0,
            eye_enlarge: 0.0,
            nose_slim: 0.0,
            mouth_smile: 0.0,
            forehead: 0.0,
            teeth_whiten: 0.0,
            eye_brighten: 0.0,
            lip_intensity: 0.0,
            lip_color: "rose".into(),
            blush: 0.0,
            brow_enhance: 0.0,
            hair_polish: 0.0,
            bg_blur: 0.0,
            bg_clean: 0.0,
            bg_mode: "original".into(),
            cloth_smooth: 0.0,
            liquify: Vec::new(),
            vignette: 0.0,
            mask: None,
            split_x: 0.0,
        }
    }
}

impl RetouchParams {
    pub fn has_any_effect(&self) -> bool {
        self.has_warp()
            || self.has_skin_or_detail()
            || self.has_makeup()
            || self.has_background()
            || self.cloth_smooth > 0.0
            || self.vignette > 0.0
    }

    pub fn has_warp(&self) -> bool {
        self.face_slim.abs() > 0.5
            || self.chin_length.abs() > 0.5
            || self.eye_enlarge > 0.5
            || self.nose_slim.abs() > 0.5
            || self.mouth_smile.abs() > 0.5
            || self.forehead.abs() > 0.5
            || !self.liquify.is_empty()
    }

    pub fn has_skin_or_detail(&self) -> bool {
        self.blemish > 0.5
            || self.skin_smooth > 0.5
            || self.skin_whiten > 0.5
            || self.dark_circles > 0.5
            || self.contour_3d > 0.5
            || self.sharpen > 0.5
    }

    pub fn has_makeup(&self) -> bool {
        self.teeth_whiten > 0.5
            || self.eye_brighten > 0.5
            || self.lip_intensity > 0.5
            || self.blush > 0.5
            || self.brow_enhance > 0.5
            || self.hair_polish > 0.5
    }

    pub fn has_background(&self) -> bool {
        self.bg_blur > 0.5
            || self.bg_clean > 0.5
            || (!self.bg_mode.is_empty() && self.bg_mode != "original")
    }
}

#[derive(Debug, Clone)]
struct FaceAnchors {
    center: [f32; 2],
    face_w: f32,
    face_h: f32,
    left_eye: [f32; 2],
    right_eye: [f32; 2],
    eye_dist: f32,
    nose_tip: [f32; 2],
    left_ala: [f32; 2],
    right_ala: [f32; 2],
    left_mouth: [f32; 2],
    right_mouth: [f32; 2],
    jaw_left: [f32; 2],
    jaw_right: [f32; 2],
    cheek_left: [f32; 2],
    cheek_right: [f32; 2],
    chin_tip: [f32; 2],
    forehead_top: [f32; 2],
}

impl PortraitAnalysis {
    pub fn has_matte(&self) -> bool {
        self.matte_w > 0
            && self.matte_h > 0
            && self.matte.len() == (self.matte_w as usize * self.matte_h as usize)
    }

    pub fn has_parsing(&self) -> bool {
        self.parse_w > 0
            && self.parse_h > 0
            && self.parse_classes.len() == (self.parse_w as usize * self.parse_h as usize)
            && self.parse_crop[2] > 0.0
            && self.parse_crop[3] > 0.0
    }

    /// Bilinearly sample portrait foreground alpha (0.0..1.0) at normalized (u, v).
    #[inline]
    pub fn sample_matte(&self, u: f32, v: f32, fallback_mask: Option<[f32; 4]>) -> f32 {
        if self.has_matte() {
            let fx = (u.clamp(0.0, 1.0) * (self.matte_w - 1) as f32).clamp(0.0, (self.matte_w - 1) as f32);
            let fy = (v.clamp(0.0, 1.0) * (self.matte_h - 1) as f32).clamp(0.0, (self.matte_h - 1) as f32);
            let x0 = fx.floor() as usize;
            let y0 = fy.floor() as usize;
            let x1 = (x0 + 1).min(self.matte_w as usize - 1);
            let y1 = (y0 + 1).min(self.matte_h as usize - 1);
            let tx = fx - x0 as f32;
            let ty = fy - y0 as f32;
            let w = self.matte_w as usize;
            let a00 = self.matte[y0 * w + x0] as f32;
            let a10 = self.matte[y0 * w + x1] as f32;
            let a01 = self.matte[y1 * w + x0] as f32;
            let a11 = self.matte[y1 * w + x1] as f32;
            let top = a00 + (a10 - a00) * tx;
            let bot = a01 + (a11 - a01) * tx;
            return ((top + (bot - top) * ty) / 255.0).clamp(0.0, 1.0);
        }
        // Fallback smooth portrait oval when MODNet matte is unavailable.
        let m = fallback_mask.unwrap_or([0.2, 0.12, 0.6, 0.76]);
        let rx = (m[2] * 0.5).max(0.05);
        let ry = (m[3] * 0.5).max(0.05);
        let dx = (u - (m[0] + rx)) / rx;
        let dy = (v - (m[1] + ry)) / ry;
        let dist = (dx * dx + dy * dy).sqrt();
        (1.0 - smoothstep(0.85, 1.22, dist)).clamp(0.0, 1.0)
    }

    /// Sample fractional membership (0.0..1.0) in a bitmask of BiSeNet semantic classes
    /// using 2x2 bilinear interpolation for smooth feathering at edges.
    #[inline]
    pub fn sample_class_weight(&self, u: f32, v: f32, class_mask: u32) -> f32 {
        if !self.has_parsing() {
            return 0.0;
        }
        let [cx, cy, cw, ch] = self.parse_crop;
        let lu = (u - cx) / cw;
        let lv = (v - cy) / ch;
        if !(0.0..=1.0).contains(&lu) || !(0.0..=1.0).contains(&lv) {
            return 0.0;
        }
        let fx = (lu * (self.parse_w - 1) as f32).clamp(0.0, (self.parse_w - 1) as f32);
        let fy = (lv * (self.parse_h - 1) as f32).clamp(0.0, (self.parse_h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.parse_w as usize - 1);
        let y1 = (y0 + 1).min(self.parse_h as usize - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let w = self.parse_w as usize;
        let hit = |idx: usize| -> f32 {
            let c = self.parse_classes[idx];
            if c < 32 && (class_mask & (1u32 << c)) != 0 {
                1.0
            } else {
                0.0
            }
        };
        let v00 = hit(y0 * w + x0);
        let v10 = hit(y0 * w + x1);
        let v01 = hit(y1 * w + x0);
        let v11 = hit(y1 * w + x1);
        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;
        top + (bot - top) * ty
    }

    fn class_stats(&self, class_mask: u32) -> Option<([f32; 2], [f32; 4])> {
        if !self.has_parsing() {
            return None;
        }
        let w = self.parse_w as usize;
        let h = self.parse_h as usize;
        let [cx, cy, cw, ch] = self.parse_crop;
        let mut sx = 0.0f64;
        let mut sy = 0.0f64;
        let mut cnt = 0usize;
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let c = self.parse_classes[y * w + x];
                if c < 32 && (class_mask & (1u32 << c)) != 0 {
                    let u = cx + (x as f32 / (w - 1).max(1) as f32) * cw;
                    let v = cy + (y as f32 / (h - 1).max(1) as f32) * ch;
                    sx += u as f64;
                    sy += v as f64;
                    cnt += 1;
                    min_x = min_x.min(u);
                    min_y = min_y.min(v);
                    max_x = max_x.max(u);
                    max_y = max_y.max(v);
                }
            }
        }
        if cnt < 4 {
            return None;
        }
        Some((
            [(sx / cnt as f64) as f32, (sy / cnt as f64) as f32],
            [min_x, min_y, (max_x - min_x).max(0.002), (max_y - min_y).max(0.002)],
        ))
    }
}

// CelebAMask-HQ BiSeNet class bitmasks
const CLS_SKIN: u32 = (1 << 1) | (1 << 10) | (1 << 14);
const CLS_FACE_SKIN: u32 = (1 << 1) | (1 << 10);
const CLS_BROWS: u32 = (1 << 2) | (1 << 3);
const CLS_L_EYE: u32 = 1 << 4;
const CLS_R_EYE: u32 = 1 << 5;
const CLS_EYES: u32 = CLS_L_EYE | CLS_R_EYE;
const CLS_NOSE: u32 = 1 << 10;
const CLS_MOUTH_INNER: u32 = 1 << 11;
const CLS_LIPS: u32 = (1 << 12) | (1 << 13);
const CLS_CLOTH: u32 = 1 << 16;
const CLS_HAIR: u32 = 1 << 17;

impl FaceAnchors {
    fn from_analysis(analysis: &PortraitAnalysis, fallback_mask: Option<[f32; 4]>) -> Option<Self> {
        let base_box = if let Some(f) = &analysis.face {
            [f.x, f.y, f.w, f.h]
        } else if let Some((_, b)) = analysis.class_stats(CLS_FACE_SKIN) {
            b
        } else if !analysis.landmarks.is_empty() {
            let mut min_x = 1.0f32;
            let mut min_y = 1.0f32;
            let mut max_x = 0.0f32;
            let mut max_y = 0.0f32;
            for &[x, y] in &analysis.landmarks {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
            [min_x, min_y, (max_x - min_x).max(0.05), (max_y - min_y).max(0.05)]
        } else if let Some(m) = fallback_mask {
            m
        } else {
            return None;
        };

        let [fx, fy, fw, fh] = base_box;
        let center = [fx + fw * 0.5, fy + fh * 0.5];

        // Resolve exact eye centers from BiSeNet or anatomical ratios
        let (mut left_eye, mut right_eye) = (
            [fx + fw * 0.32, fy + fh * 0.39],
            [fx + fw * 0.68, fy + fh * 0.39],
        );
        if let (Some((e1, _)), Some((e2, _))) = (
            analysis.class_stats(CLS_L_EYE),
            analysis.class_stats(CLS_R_EYE),
        ) {
            if e1[0] <= e2[0] {
                left_eye = e1;
                right_eye = e2;
            } else {
                left_eye = e2;
                right_eye = e1;
            }
        }
        let eye_dist = ((right_eye[0] - left_eye[0]).powi(2)
            + (right_eye[1] - left_eye[1]).powi(2))
        .sqrt()
        .max(fw * 0.28);

        let (nose_tip, left_ala, right_ala) =
            if let Some((nc, nb)) = analysis.class_stats(CLS_NOSE) {
                (
                    [nc[0], nb[1] + nb[3] * 0.72],
                    [nb[0] + nb[2] * 0.08, nb[1] + nb[3] * 0.78],
                    [nb[0] + nb[2] * 0.92, nb[1] + nb[3] * 0.78],
                )
            } else {
                (
                    [center[0], fy + fh * 0.58],
                    [center[0] - fw * 0.13, fy + fh * 0.60],
                    [center[0] + fw * 0.13, fy + fh * 0.60],
                )
            };

        let (left_mouth, right_mouth) =
            if let Some((mc, mb)) = analysis.class_stats(CLS_LIPS | CLS_MOUTH_INNER) {
                ([mb[0], mc[1]], [mb[0] + mb[2], mc[1]])
            } else {
                (
                    [center[0] - fw * 0.19, fy + fh * 0.76],
                    [center[0] + fw * 0.19, fy + fh * 0.76],
                )
            };

        // Refine jawline/chin bounds from face skin mask or landmarks
        let skin_box = analysis
            .class_stats(CLS_FACE_SKIN)
            .map(|(_, b)| b)
            .unwrap_or(base_box);
        let [sx, sy, sw, sh] = skin_box;
        let jaw_left = [sx + sw * 0.08, sy + sh * 0.72];
        let jaw_right = [sx + sw * 0.92, sy + sh * 0.72];
        let cheek_left = [sx + sw * 0.12, sy + sh * 0.56];
        let cheek_right = [sx + sw * 0.88, sy + sh * 0.56];
        let chin_tip = [sx + sw * 0.5, sy + sh * 0.96];
        let forehead_top = [sx + sw * 0.5, sy + sh * 0.08];

        Some(Self {
            center,
            face_w: sw.max(fw),
            face_h: sh.max(fh),
            left_eye,
            right_eye,
            eye_dist,
            nose_tip,
            left_ala,
            right_ala,
            left_mouth,
            right_mouth,
            jaw_left,
            jaw_right,
            cheek_left,
            cheek_right,
            chin_tip,
            forehead_top,
        })
    }
}

#[derive(Clone, Copy)]
enum WarpOp {
    /// Local push displacement (moves pixels from `src` toward `src + delta`).
    Push {
        cx: f32,
        cy: f32,
        dx: f32,
        dy: f32,
        r2: f32,
    },
    /// Smooth radial magnification centered at (cx, cy).
    Magnify {
        cx: f32,
        cy: f32,
        r2: f32,
        strength: f32,
    },
}

fn build_warp_ops(params: &RetouchParams, anchors: Option<&FaceAnchors>, aspect: f32) -> Vec<WarpOp> {
    let mut ops = Vec::new();
    let ax = aspect; // x scaled by aspect so circles stay circular in normalized space

    if let Some(a) = anchors {
        let fw = a.face_w;
        let fh = a.face_h;

        // 1. Face Slim (slims cheeks + lower jaw symmetrically inward toward face center)
        if params.face_slim.abs() > 0.5 {
            let s = (params.face_slim / 100.0).clamp(-1.0, 1.0);
            let r_jaw = (fw * 0.38).max(0.03);
            let r_cheek = (fw * 0.34).max(0.03);
            let shift_jaw = fw * 0.075 * s;
            let shift_cheek = fw * 0.055 * s;
            ops.push(WarpOp::Push {
                cx: a.jaw_left[0] * ax,
                cy: a.jaw_left[1],
                dx: shift_jaw * ax,
                dy: -fh * 0.015 * s,
                r2: (r_jaw * ax).powi(2),
            });
            ops.push(WarpOp::Push {
                cx: a.jaw_right[0] * ax,
                cy: a.jaw_right[1],
                dx: -shift_jaw * ax,
                dy: -fh * 0.015 * s,
                r2: (r_jaw * ax).powi(2),
            });
            ops.push(WarpOp::Push {
                cx: a.cheek_left[0] * ax,
                cy: a.cheek_left[1],
                dx: shift_cheek * ax,
                dy: 0.0,
                r2: (r_cheek * ax).powi(2),
            });
            ops.push(WarpOp::Push {
                cx: a.cheek_right[0] * ax,
                cy: a.cheek_right[1],
                dx: -shift_cheek * ax,
                dy: 0.0,
                r2: (r_cheek * ax).powi(2),
            });
        }

        // 2. Chin Length / V-Chin
        if params.chin_length.abs() > 0.5 {
            let s = (params.chin_length / 100.0).clamp(-1.0, 1.0);
            let r = (fw * 0.34).max(0.025);
            ops.push(WarpOp::Push {
                cx: a.chin_tip[0] * ax,
                cy: a.chin_tip[1],
                dx: 0.0,
                dy: fh * 0.065 * s,
                r2: (r * ax).powi(2),
            });
        }

        // 3. Eye Enlarge (local radial magnification around both eyes)
        if params.eye_enlarge > 0.5 {
            let s = (params.eye_enlarge / 100.0).clamp(0.0, 1.0) * 0.24;
            let r = (a.eye_dist * 0.36).max(0.02);
            for eye in [a.left_eye, a.right_eye] {
                ops.push(WarpOp::Magnify {
                    cx: eye[0] * ax,
                    cy: eye[1],
                    r2: (r * ax).powi(2),
                    strength: s,
                });
            }
        }

        // 4. Nose Slim (pinches nostril wings inward)
        if params.nose_slim.abs() > 0.5 {
            let s = (params.nose_slim / 100.0).clamp(-1.0, 1.0);
            let r = (a.eye_dist * 0.32).max(0.018);
            let shift = fw * 0.036 * s;
            ops.push(WarpOp::Push {
                cx: a.left_ala[0] * ax,
                cy: a.left_ala[1],
                dx: shift * ax,
                dy: 0.0,
                r2: (r * ax).powi(2),
            });
            ops.push(WarpOp::Push {
                cx: a.right_ala[0] * ax,
                cy: a.right_ala[1],
                dx: -shift * ax,
                dy: 0.0,
                r2: (r * ax).powi(2),
            });
        }

        // 5. Mouth Smile (lifts mouth corners gently upward and outward)
        if params.mouth_smile.abs() > 0.5 {
            let s = (params.mouth_smile / 100.0).clamp(-1.0, 1.0);
            let r = (a.eye_dist * 0.28).max(0.018);
            let lift = fh * 0.03 * s;
            let spread = fw * 0.018 * s;
            ops.push(WarpOp::Push {
                cx: a.left_mouth[0] * ax,
                cy: a.left_mouth[1],
                dx: -spread * ax,
                dy: -lift,
                r2: (r * ax).powi(2),
            });
            ops.push(WarpOp::Push {
                cx: a.right_mouth[0] * ax,
                cy: a.right_mouth[1],
                dx: spread * ax,
                dy: -lift,
                r2: (r * ax).powi(2),
            });
        }

        // 6. Forehead Height
        if params.forehead.abs() > 0.5 {
            let s = (params.forehead / 100.0).clamp(-1.0, 1.0);
            let r = (fw * 0.45).max(0.03);
            ops.push(WarpOp::Push {
                cx: a.forehead_top[0] * ax,
                cy: a.forehead_top[1],
                dx: 0.0,
                dy: fh * 0.055 * s,
                r2: (r * ax).powi(2),
            });
        }
    }

    // 7. Manual Liquify brush strokes
    for stroke in &params.liquify {
        let r = stroke.radius.clamp(0.01, 0.45);
        let str_k = stroke.strength.clamp(0.0, 1.0);
        if str_k <= 0.001 {
            continue;
        }
        ops.push(WarpOp::Push {
            cx: stroke.from_x * ax,
            cy: stroke.from_y,
            dx: (stroke.to_x - stroke.from_x) * ax * str_k,
            dy: (stroke.to_y - stroke.from_y) * str_k,
            r2: (r * ax.min(1.0)).powi(2).max(1e-5),
        });
    }

    ops
}

/// Evaluate inverse warp coordinate (source pixel to fetch for output pixel `(u, v)`).
#[inline]
fn inverse_warp(u: f32, v: f32, ops: &[WarpOp], aspect: f32) -> (f32, f32) {
    let mut px = u * aspect;
    let mut py = v;
    // Reverse order so sequential manual strokes compose intuitively
    for op in ops.iter().rev() {
        match *op {
            WarpOp::Push { cx, cy, dx, dy, r2 } => {
                let vx = px - cx;
                let vy = py - cy;
                let d2 = vx * vx + vy * vy;
                if d2 < r2 {
                    let t = 1.0 - d2 / r2;
                    let w = t * t;
                    px -= dx * w;
                    py -= dy * w;
                }
            }
            WarpOp::Magnify { cx, cy, r2, strength } => {
                let vx = px - cx;
                let vy = py - cy;
                let d2 = vx * vx + vy * vy;
                if d2 < r2 {
                    let t = 1.0 - d2 / r2;
                    let scale = 1.0 - strength * t * t;
                    px = cx + vx * scale;
                    py = cy + vy * scale;
                }
            }
        }
    }
    ((px / aspect).clamp(0.0, 1.0), py.clamp(0.0, 1.0))
}

#[inline]
fn sample_bilinear(src: &[u8], w: usize, h: usize, u: f32, v: f32) -> [f32; 4] {
    let fx = (u * (w - 1) as f32).clamp(0.0, (w - 1) as f32);
    let fy = (v * (h - 1) as f32).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = src[i00 + c] as f32 + (src[i10 + c] as f32 - src[i00 + c] as f32) * tx;
        let bot = src[i01 + c] as f32 + (src[i11 + c] as f32 - src[i01 + c] as f32) * tx;
        out[c] = top + (bot - top) * ty;
    }
    out
}

/// Fast separable box blur on RGBA buffer.
fn box_blur_rgba(src: &[u8], w: usize, h: usize, radius: usize) -> Vec<u8> {
    let r = radius.clamp(1, 36);
    let win = (r * 2 + 1) as u32;
    let mut tmp = vec![0u8; src.len()];
    let mut dst = vec![0u8; src.len()];

    for y in 0..h {
        let row = y * w * 4;
        let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
        for k in -(r as isize)..=(r as isize) {
            let cx = k.clamp(0, (w - 1) as isize) as usize;
            let p = row + cx * 4;
            sr += src[p] as u32;
            sg += src[p + 1] as u32;
            sb += src[p + 2] as u32;
        }
        for x in 0..w {
            let o = row + x * 4;
            tmp[o] = ((sr + win / 2) / win) as u8;
            tmp[o + 1] = ((sg + win / 2) / win) as u8;
            tmp[o + 2] = ((sb + win / 2) / win) as u8;
            tmp[o + 3] = src[o + 3];
            let rem = row + x.saturating_sub(r) * 4;
            let add = row + (x + r + 1).min(w - 1) * 4;
            sr = sr + src[add] as u32 - src[rem] as u32;
            sg = sg + src[add + 1] as u32 - src[rem + 1] as u32;
            sb = sb + src[add + 2] as u32 - src[rem + 2] as u32;
        }
    }

    for x in 0..w {
        let (mut sr, mut sg, mut sb) = (0u32, 0u32, 0u32);
        for k in -(r as isize)..=(r as isize) {
            let cy = k.clamp(0, (h - 1) as isize) as usize;
            let p = (cy * w + x) * 4;
            sr += tmp[p] as u32;
            sg += tmp[p + 1] as u32;
            sb += tmp[p + 2] as u32;
        }
        for y in 0..h {
            let o = (y * w + x) * 4;
            dst[o] = ((sr + win / 2) / win) as u8;
            dst[o + 1] = ((sg + win / 2) / win) as u8;
            dst[o + 2] = ((sb + win / 2) / win) as u8;
            dst[o + 3] = tmp[o + 3];
            let rem = (y.saturating_sub(r) * w + x) * 4;
            let add = ((y + r + 1).min(h - 1) * w + x) * 4;
            sr = sr + tmp[add] as u32 - tmp[rem] as u32;
            sg = sg + tmp[add + 1] as u32 - tmp[rem + 1] as u32;
            sb = sb + tmp[add + 2] as u32 - tmp[rem + 2] as u32;
        }
    }
    dst
}

/// Foreground-aware separable blur for halo-free optical bokeh:
/// blurs background pixels weighted by `(1 - alpha)` so foreground subject colors
/// never bleed into the background bokeh.
fn background_bokeh_blur(
    src: &[u8],
    bg_weight: &[f32],
    w: usize,
    h: usize,
    radius: usize,
) -> Vec<u8> {
    let r = radius.clamp(2, 40);
    let mut tmp = vec![0.0f32; w * h * 4];
    let mut dst = vec![0u8; src.len()];

    // Horizontal pass (premultiplied by bg_weight)
    for y in 0..h {
        let row = y * w;
        let (mut sr, mut sg, mut sb, mut sw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for k in -(r as isize)..=(r as isize) {
            let cx = k.clamp(0, (w - 1) as isize) as usize;
            let idx = row + cx;
            let wt = bg_weight[idx];
            let p = idx * 4;
            sr += src[p] as f32 * wt;
            sg += src[p + 1] as f32 * wt;
            sb += src[p + 2] as f32 * wt;
            sw += wt;
        }
        for x in 0..w {
            let o = (row + x) * 4;
            tmp[o] = sr;
            tmp[o + 1] = sg;
            tmp[o + 2] = sb;
            tmp[o + 3] = sw;
            let rem_idx = row + x.saturating_sub(r);
            let add_idx = row + (x + r + 1).min(w - 1);
            let rw = bg_weight[rem_idx];
            let aw = bg_weight[add_idx];
            sr += src[add_idx * 4] as f32 * aw - src[rem_idx * 4] as f32 * rw;
            sg += src[add_idx * 4 + 1] as f32 * aw - src[rem_idx * 4 + 1] as f32 * rw;
            sb += src[add_idx * 4 + 2] as f32 * aw - src[rem_idx * 4 + 2] as f32 * rw;
            sw += aw - rw;
        }
    }

    // Vertical pass + normalization
    for x in 0..w {
        let (mut sr, mut sg, mut sb, mut sw) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for k in -(r as isize)..=(r as isize) {
            let cy = k.clamp(0, (h - 1) as isize) as usize;
            let p = (cy * w + x) * 4;
            sr += tmp[p];
            sg += tmp[p + 1];
            sb += tmp[p + 2];
            sw += tmp[p + 3];
        }
        for y in 0..h {
            let idx = y * w + x;
            let o = idx * 4;
            if sw > 0.05 {
                let inv = 1.0 / sw;
                dst[o] = (sr * inv).clamp(0.0, 255.0).round() as u8;
                dst[o + 1] = (sg * inv).clamp(0.0, 255.0).round() as u8;
                dst[o + 2] = (sb * inv).clamp(0.0, 255.0).round() as u8;
            } else {
                dst[o] = src[o];
                dst[o + 1] = src[o + 1];
                dst[o + 2] = src[o + 2];
            }
            dst[o + 3] = src[o + 3];
            let rem = (y.saturating_sub(r) * w + x) * 4;
            let add = ((y + r + 1).min(h - 1) * w + x) * 4;
            sr += tmp[add] - tmp[rem];
            sg += tmp[add + 1] - tmp[rem + 1];
            sb += tmp[add + 2] - tmp[rem + 2];
            sw += tmp[add + 3] - tmp[rem + 3];
        }
    }
    dst
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn is_ycbcr_skin(r: f32, g: f32, b: f32) -> bool {
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    let cb = 128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b;
    let cr = 128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b;
    luma > 48.0 && (75.0..=129.0).contains(&cb) && (131.0..=176.0).contains(&cr)
}

fn lip_rgb(name: &str) -> [f32; 3] {
    match name {
        "coral" => [232.0, 96.0, 74.0],
        "berry" => [164.0, 42.0, 82.0],
        "nude" => [206.0, 126.0, 110.0],
        "crimson" => [196.0, 28.0, 46.0],
        _ => [216.0, 76.0, 102.0], // rose
    }
}

fn studio_bg_rgb(mode: &str) -> Option<[f32; 3]> {
    match mode {
        "white" => Some([246.0, 246.0, 248.0]),
        "blue" => Some([46.0, 124.0, 208.0]),
        "red" => Some([202.0, 40.0, 46.0]),
        "gray" => Some([126.0, 130.0, 136.0]),
        "dark" => Some([26.0, 25.0, 28.0]),
        _ => None,
    }
}

/// Apply the complete LK Magic-inspired portrait retouch pipeline in-place on an RGBA8 buffer.
pub fn apply_portrait_retouch(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    params: &RetouchParams,
    analysis: &PortraitAnalysis,
    custom_bg: Option<(&[u8], u32, u32)>,
) -> Result<(), String> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || rgba.len() != w * h * 4 {
        return Err("Invalid RGBA buffer dimensions".into());
    }
    if !params.has_any_effect() {
        return Ok(());
    }

    let min_x = if params.split_x > 0.0 && params.split_x < 1.0 {
        (params.split_x * w as f32).round() as usize
    } else {
        0
    };
    let aspect = w as f32 / h as f32;
    let anchors = FaceAnchors::from_analysis(analysis, params.mask);

    // -------------------------------------------------------------------------
    // Stage 1: Unified Single-Pass Geometric Warp (Face Reshape + Manual Liquify)
    // -------------------------------------------------------------------------
    let warp_ops = if params.has_warp() {
        build_warp_ops(params, anchors.as_ref(), aspect)
    } else {
        Vec::new()
    };

    if !warp_ops.is_empty() {
        let src = rgba.to_vec();
        let inv_w = 1.0 / (w.saturating_sub(1).max(1)) as f32;
        let inv_h = 1.0 / (h.saturating_sub(1).max(1)) as f32;
        for y in 0..h {
            let v = y as f32 * inv_h;
            for x in min_x..w {
                let u = x as f32 * inv_w;
                let (su, sv) = inverse_warp(u, v, &warp_ops, aspect);
                if (su - u).abs() > 1e-5 || (sv - v).abs() > 1e-5 {
                    let px = sample_bilinear(&src, w, h, su, sv);
                    let o = (y * w + x) * 4;
                    rgba[o] = px[0].clamp(0.0, 255.0).round() as u8;
                    rgba[o + 1] = px[1].clamp(0.0, 255.0).round() as u8;
                    rgba[o + 2] = px[2].clamp(0.0, 255.0).round() as u8;
                    rgba[o + 3] = px[3].clamp(0.0, 255.0).round() as u8;
                }
            }
        }
    }

    // Helper mapping output pixel (u, v) to analysis coordinate (warped consistently!)
    let map_uv = |u: f32, v: f32| -> (f32, f32) {
        if warp_ops.is_empty() {
            (u, v)
        } else {
            inverse_warp(u, v, &warp_ops, aspect)
        }
    };

    let inv_w = 1.0 / (w.saturating_sub(1).max(1)) as f32;
    let inv_h = 1.0 / (h.saturating_sub(1).max(1)) as f32;
    let dim = w.max(h) as f32;
    let has_parsing = analysis.has_parsing();

    // -------------------------------------------------------------------------
    // Stage 2 & 3: Skin Blemish Removal, Studio Frequency Separation Smooth,
    // Skin Whitening, Dark Circle Softening, 3D Contour & Sharpen
    // -------------------------------------------------------------------------
    if params.has_skin_or_detail() {
        let blemish_k = (params.blemish / 100.0).clamp(0.0, 1.0);
        let smooth_k = (params.skin_smooth / 100.0).clamp(0.0, 1.0);
        let whiten_k = (params.skin_whiten / 100.0).clamp(0.0, 1.0);
        let dark_k = (params.dark_circles / 100.0).clamp(0.0, 1.0);
        let contour_k = (params.contour_3d / 100.0).clamp(0.0, 1.0);
        let sharp_k = (params.sharpen / 100.0).clamp(0.0, 1.0);

        let low_r = (dim / 340.0).round().clamp(1.0, 14.0) as usize;
        let tone_r = (dim / 115.0).round().clamp(3.0, 26.0) as usize;
        let low_blur = if smooth_k > 0.0 || sharp_k > 0.0 || blemish_k > 0.0 {
            Some(box_blur_rgba(rgba, w, h, low_r))
        } else {
            None
        };
        let tone_blur = if smooth_k > 0.0 || blemish_k > 0.0 || dark_k > 0.0 {
            Some(box_blur_rgba(rgba, w, h, tone_r))
        } else {
            None
        };

        for y in 0..h {
            let v = y as f32 * inv_h;
            for x in min_x..w {
                let u = x as f32 * inv_w;
                let i = (y * w + x) * 4;
                let mut r = rgba[i] as f32;
                let mut g = rgba[i + 1] as f32;
                let mut b = rgba[i + 2] as f32;

                // Optional explicit user ellipse mask restriction
                if let Some(m) = params.mask {
                    let rx = (m[2] * 0.5).max(0.01);
                    let ry = (m[3] * 0.5).max(0.01);
                    let dx = (u - (m[0] + rx)) / rx;
                    let dy = (v - (m[1] + ry)) / ry;
                    if dx * dx + dy * dy > 1.0 {
                        continue;
                    }
                }

                let (au, av) = map_uv(u, v);
                let skin_w = if has_parsing {
                    let s = analysis.sample_class_weight(au, av, CLS_SKIN);
                    // Exclude eyes, brows, lips, teeth strictly
                    let guard = analysis.sample_class_weight(au, av, CLS_EYES | CLS_BROWS | CLS_LIPS | CLS_MOUTH_INNER);
                    (s * (1.0 - guard)).clamp(0.0, 1.0)
                } else if is_ycbcr_skin(r, g, b) {
                    1.0
                } else {
                    0.0
                };

                // 2. AI Blemish / Acne Removal (strictly on skin mask)
                if blemish_k > 0.0 && skin_w > 0.2 {
                    if let Some(ref tb) = tone_blur {
                        let tr = tb[i] as f32;
                        let tg = tb[i + 1] as f32;
                        let tb_v = tb[i + 2] as f32;
                        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                        let tluma = 0.299 * tr + 0.587 * tg + 0.114 * tb_v;
                        let dark_spot = (tluma - luma).max(0.0);
                        let red_spot = ((r - g) - (tr - tg)).max(0.0);
                        let edge_diff = (r - tr).abs() + (g - tg).abs() + (b - tb_v).abs();
                        // Target localized spots (dark or red blemishes), avoiding strong structural boundaries
                        if (dark_spot > 7.5 || red_spot > 6.5) && edge_diff < 210.0 {
                            let spot_mag = ((dark_spot - 6.0).max(0.0) / 28.0)
                                .max((red_spot - 5.0).max(0.0) / 22.0)
                                .clamp(0.0, 1.0);
                            let mix = blemish_k * skin_w * spot_mag * 0.92;
                            r += (tr - r) * mix;
                            g += (tg - g) * mix;
                            b += (tb_v - b) * mix;
                        }
                    }
                }

                // 3. Studio Frequency Separation + Neutral Grey Skin Smooth
                if smooth_k > 0.0 && skin_w > 0.05 {
                    if let (Some(lb), Some(tb)) = (&low_blur, &tone_blur) {
                        let lr = lb[i] as f32;
                        let lg = lb[i + 1] as f32;
                        let lb_v = lb[i + 2] as f32;
                        let tr = tb[i] as f32;
                        let tg = tb[i + 1] as f32;
                        let tb_v = tb[i + 2] as f32;
                        let diff = (r - lr).abs() + (g - lg).abs() + (b - lb_v).abs();
                        if diff < 88.0 {
                            let edge_keep = 1.0 - diff / 88.0;
                            let w_eff = smooth_k * skin_w * edge_keep * edge_keep;
                            // High-frequency pore detail kept naturally (0.48..0.85)
                            let hi_keep = 1.0 - 0.52 * w_eff;
                            // Mid-frequency blotchiness leveled smoothly toward Neutral Grey tone_blur
                            let low_r_even = lr + (tr - lr) * (0.68 * w_eff);
                            let low_g_even = lg + (tg - lg) * (0.68 * w_eff);
                            let low_b_even = lb_v + (tb_v - lb_v) * (0.68 * w_eff);
                            r = low_r_even + (r - lr) * hi_keep;
                            g = low_g_even + (g - lg) * hi_keep;
                            b = low_b_even + (b - lb_v) * hi_keep;
                        }
                    }
                }

                // 3b. Under-Eye Dark Circles & Nasolabial Fold Softening
                if dark_k > 0.0 && skin_w > 0.1 {
                    if let (Some(a), Some(tb)) = (&anchors, &tone_blur) {
                        let rx = (a.eye_dist * 0.34).max(0.015);
                        let ry = (a.eye_dist * 0.16).max(0.01);
                        let mut zone = 0.0f32;
                        for eye in [a.left_eye, a.right_eye] {
                            let ux = (au - eye[0]) / rx;
                            let uy = (av - (eye[1] + a.eye_dist * 0.22)) / ry;
                            let d2 = ux * ux + uy * uy;
                            if d2 < 1.0 {
                                zone = zone.max((1.0 - d2) * (1.0 - d2));
                            }
                        }
                        // Nasolabial fold arcs between nose wings and mouth corners
                        let nrx = (a.eye_dist * 0.18).max(0.012);
                        let nry = (a.eye_dist * 0.28).max(0.015);
                        for (ala, mc) in [(a.left_ala, a.left_mouth), (a.right_ala, a.right_mouth)] {
                            let mx = (ala[0] + mc[0]) * 0.5;
                            let my = (ala[1] + mc[1]) * 0.5;
                            let ux = (au - mx) / nrx;
                            let uy = (av - my) / nry;
                            let d2 = ux * ux + uy * uy;
                            if d2 < 1.0 {
                                zone = zone.max((1.0 - d2) * (1.0 - d2) * 0.75);
                            }
                        }
                        if zone > 0.01 {
                            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                            let tluma = 0.299 * tb[i] as f32 + 0.587 * tb[i + 1] as f32 + 0.114 * tb[i + 2] as f32;
                            let shadow_lift = (tluma - luma).max(0.0) * 0.75 + 14.0;
                            let lift = shadow_lift * dark_k * skin_w * zone * 0.65;
                            r += lift * 1.05;
                            g += lift * 1.02;
                            b += lift * 0.90; // subtly counter bluish under-eye tint
                        }
                    }
                }

                // 3c. Skin Whitening / Brightening
                if whiten_k > 0.0 && skin_w > 0.05 {
                    let lift = whiten_k * skin_w * 0.24;
                    // Smooth highlight-safe curve (lifts midtones without clipping whites)
                    r += (255.0 - r) * lift * 0.88;
                    g += (255.0 - g) * lift * 0.94;
                    b += (255.0 - b) * lift * 1.02;
                }

                // 3d. 3D Face Contour (Highlight nose bridge & forehead, subtle jaw shadow)
                if contour_k > 0.0 && skin_w > 0.1 {
                    if let Some(a) = &anchors {
                        let nb_x = (au - a.nose_tip[0]) / (a.eye_dist * 0.14).max(0.01);
                        let nb_y = (av - (a.left_eye[1] + a.nose_tip[1]) * 0.5) / (a.face_h * 0.22).max(0.02);
                        let nose_hi = (1.0 - (nb_x * nb_x + nb_y * nb_y)).max(0.0);
                        let fh_x = (au - a.center[0]) / (a.face_w * 0.26).max(0.02);
                        let fh_y = (av - (a.forehead_top[1] + a.face_h * 0.12)) / (a.face_h * 0.14).max(0.015);
                        let fh_hi = (1.0 - (fh_x * fh_x + fh_y * fh_y)).max(0.0) * 0.7;
                        let hi = nose_hi.max(fh_hi);
                        let mut sh = 0.0f32;
                        for jaw in [a.jaw_left, a.jaw_right] {
                            let jx = (au - jaw[0]) / (a.face_w * 0.22).max(0.015);
                            let jy = (av - jaw[1]) / (a.face_h * 0.24).max(0.015);
                            sh = sh.max((1.0 - (jx * jx + jy * jy)).max(0.0));
                        }
                        let delta = (hi * 18.0 - sh * 14.0) * contour_k * skin_w;
                        r += delta;
                        g += delta;
                        b += delta;
                    }
                }

                // 3e. Unsharp Mask Sharpen
                if sharp_k > 0.0 {
                    if let Some(ref lb) = low_blur {
                        let gain = sharp_k * 0.85;
                        r += (r - lb[i] as f32) * gain;
                        g += (g - lb[i + 1] as f32) * gain;
                        b += (b - lb[i + 2] as f32) * gain;
                    }
                }

                rgba[i] = r.clamp(0.0, 255.0).round() as u8;
                rgba[i + 1] = g.clamp(0.0, 255.0).round() as u8;
                rgba[i + 2] = b.clamp(0.0, 255.0).round() as u8;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Stage 4: Semantic Makeup, Teeth Whitening, Eye Brightening, Eyebrows & Hair
    // -------------------------------------------------------------------------
    if params.has_makeup() {
        let teeth_k = (params.teeth_whiten / 100.0).clamp(0.0, 1.0);
        let eye_k = (params.eye_brighten / 100.0).clamp(0.0, 1.0);
        let lip_k = (params.lip_intensity / 100.0).clamp(0.0, 1.0);
        let lip_tint = lip_rgb(&params.lip_color);
        let blush_k = (params.blush / 100.0).clamp(0.0, 1.0);
        let brow_k = (params.brow_enhance / 100.0).clamp(0.0, 1.0);
        let hair_k = (params.hair_polish / 100.0).clamp(0.0, 1.0);

        let eye_blur = if eye_k > 0.0 {
            Some(box_blur_rgba(rgba, w, h, (dim / 420.0).round().clamp(1.0, 6.0) as usize))
        } else {
            None
        };

        for y in 0..h {
            let v = y as f32 * inv_h;
            for x in min_x..w {
                let u = x as f32 * inv_w;
                let (au, av) = map_uv(u, v);
                let i = (y * w + x) * 4;
                let mut r = rgba[i] as f32;
                let mut g = rgba[i + 1] as f32;
                let mut b = rgba[i + 2] as f32;

                // Teeth Whitening (class 11 mouth interior, bright tooth pixels)
                if teeth_k > 0.0 && has_parsing {
                    let mw = analysis.sample_class_weight(au, av, CLS_MOUTH_INNER);
                    if mw > 0.05 {
                        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                        if luma > 88.0 {
                            let tooth_prob = smoothstep(88.0, 138.0, luma) * mw * teeth_k;
                            // Neutralize yellow cast and brighten gently
                            let target = (luma + (248.0 - luma) * 0.28).min(250.0);
                            let desat = 0.65 * tooth_prob;
                            r = r + (target - r) * desat;
                            g = g + (target - g) * desat;
                            b = b + ((target + 4.0).min(255.0) - b) * (desat * 1.15).min(0.95);
                        }
                    }
                }

                // Eye Brightening & Sparkle (classes 4, 5)
                if eye_k > 0.0 && has_parsing {
                    let ew = analysis.sample_class_weight(au, av, CLS_EYES);
                    if ew > 0.05 {
                        let w_eff = ew * eye_k;
                        if let Some(ref eb) = eye_blur {
                            let clarity = w_eff * 1.15;
                            r += (r - eb[i] as f32) * clarity;
                            g += (g - eb[i + 1] as f32) * clarity;
                            b += (b - eb[i + 2] as f32) * clarity;
                        }
                        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                        // Brighten sclera & catchlights while keeping dark pupil crisp
                        if luma > 95.0 {
                            let scl = smoothstep(95.0, 175.0, luma) * w_eff * 0.24;
                            r += (252.0 - r) * scl;
                            g += (253.0 - g) * scl;
                            b += (255.0 - b) * scl * 1.08;
                        }
                    }
                }

                // Lipstick / Lip Tint (classes 12, 13)
                if lip_k > 0.0 && has_parsing {
                    let lw = analysis.sample_class_weight(au, av, CLS_LIPS);
                    if lw > 0.05 {
                        let luma = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
                        // Preserve specular gloss on bright lip highlights
                        let gloss_guard = 1.0 - smoothstep(0.72, 0.94, luma) * 0.65;
                        let alpha = lw * lip_k * 0.62 * gloss_guard;
                        let soft = |base: f32, tint: f32| -> f32 {
                            let a = base / 255.0;
                            let t = tint / 255.0;
                            // Multiply + color blend for natural translucent lipstick
                            let mult = a * (0.45 + 0.72 * t);
                            let blended = mult * 0.55 + t * a.powf(0.65) * 0.45;
                            (blended * 255.0).clamp(0.0, 255.0)
                        };
                        r += (soft(r, lip_tint[0]) - r) * alpha;
                        g += (soft(g, lip_tint[1]) - g) * alpha;
                        b += (soft(b, lip_tint[2]) - b) * alpha;
                    }
                }

                // Cheek Blush (guided by anchors, masked strictly to skin)
                if blush_k > 0.0 {
                    if let Some(a) = &anchors {
                        let skin_w = if has_parsing {
                            analysis.sample_class_weight(au, av, CLS_FACE_SKIN)
                        } else if is_ycbcr_skin(r, g, b) {
                            1.0
                        } else {
                            0.0
                        };
                        if skin_w > 0.1 {
                            let rx = (a.eye_dist * 0.36).max(0.02);
                            let ry = (a.eye_dist * 0.28).max(0.018);
                            let mut w_blush = 0.0f32;
                            for (eye, side) in [(a.left_eye, -1.0f32), (a.right_eye, 1.0f32)] {
                                let cx = eye[0] + side * a.eye_dist * 0.14;
                                let cy = eye[1] + a.eye_dist * 0.48;
                                let ux = (au - cx) / rx;
                                let uy = (av - cy) / ry;
                                let d2 = ux * ux + uy * uy;
                                if d2 < 1.0 {
                                    let t = 1.0 - d2;
                                    w_blush = w_blush.max(t * t);
                                }
                            }
                            if w_blush > 0.01 {
                                let mix = w_blush * blush_k * skin_w * 0.28;
                                r += (238.0 - r) * mix * 0.85;
                                g += (118.0 - g) * mix * 0.65;
                                b += (126.0 - b) * mix * 0.65;
                            }
                        }
                    }
                }

                // Eyebrow Enhancement (classes 2, 3)
                if brow_k > 0.0 && has_parsing {
                    let bw = analysis.sample_class_weight(au, av, CLS_BROWS);
                    if bw > 0.05 {
                        let darken = 1.0 - bw * brow_k * 0.34;
                        r *= darken;
                        g *= darken;
                        b *= darken;
                    }
                }

                // Hair Polish / Richness (class 17)
                if hair_k > 0.0 && has_parsing {
                    let hw = analysis.sample_class_weight(au, av, CLS_HAIR);
                    if hw > 0.05 {
                        let w_eff = hw * hair_k;
                        let luma = (0.299 * r + 0.587 * g + 0.114 * b) / 255.0;
                        // Deepen dark hair shadows while boosting smooth sheen highlights
                        let scale = if luma < 0.45 {
                            1.0 - w_eff * 0.22 * (1.0 - luma / 0.45)
                        } else {
                            1.0 + w_eff * 0.14 * ((luma - 0.45) / 0.55)
                        };
                        r *= scale;
                        g *= scale;
                        b *= scale;
                    }
                }

                rgba[i] = r.clamp(0.0, 255.0).round() as u8;
                rgba[i + 1] = g.clamp(0.0, 255.0).round() as u8;
                rgba[i + 2] = b.clamp(0.0, 255.0).round() as u8;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Stage 5: AI Clothing De-Wrinkle (BiSeNet cloth class 16 + lower matte)
    // -------------------------------------------------------------------------
    if params.cloth_smooth > 0.5 {
        let cloth_k = (params.cloth_smooth / 100.0).clamp(0.0, 1.0);
        let cloth_r = (dim / 95.0).round().clamp(4.0, 24.0) as usize;
        let blurred = box_blur_rgba(rgba, w, h, cloth_r);
        let chin_y = anchors
            .as_ref()
            .map(|a| a.chin_tip[1] + a.face_h * 0.08)
            .unwrap_or(0.42);
        let has_matte = analysis.has_matte();

        for y in 0..h {
            let v = y as f32 * inv_h;
            for x in min_x..w {
                let u = x as f32 * inv_w;
                let (au, av) = map_uv(u, v);
                let i = (y * w + x) * 4;
                let r = rgba[i] as f32;
                let g = rgba[i + 1] as f32;
                let b = rgba[i + 2] as f32;

                let mut cloth_w = if has_parsing {
                    analysis.sample_class_weight(au, av, CLS_CLOTH)
                } else {
                    0.0
                };
                // Extend clothing mask across full torso below chin using portrait matte
                if av > chin_y && has_matte {
                    let fg = analysis.sample_matte(au, av, params.mask);
                    let not_skin_hair = if has_parsing {
                        1.0 - analysis.sample_class_weight(au, av, CLS_SKIN | CLS_HAIR)
                    } else if is_ycbcr_skin(r, g, b) {
                        0.0
                    } else {
                        1.0
                    };
                    if fg > 0.72 && not_skin_hair > 0.5 && !is_ycbcr_skin(r, g, b) {
                        cloth_w = cloth_w.max(smoothstep(0.72, 0.92, fg));
                    }
                }
                if cloth_w <= 0.05 {
                    continue;
                }
                let br = blurred[i] as f32;
                let bg = blurred[i + 1] as f32;
                let bb = blurred[i + 2] as f32;
                let diff = (r - br).abs() + (g - bg).abs() + (b - bb).abs();
                // Edge-preserving threshold preserves seams, collars & buttons while flattening wrinkles
                if diff < 68.0 {
                    let keep = 1.0 - diff / 68.0;
                    let mix = cloth_k * cloth_w * keep * keep * 0.78;
                    rgba[i] = (r + (br - r) * mix).clamp(0.0, 255.0).round() as u8;
                    rgba[i + 1] = (g + (bg - g) * mix).clamp(0.0, 255.0).round() as u8;
                    rgba[i + 2] = (b + (bb - b) * mix).clamp(0.0, 255.0).round() as u8;
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // Stage 6: AI Background Cleanup, Hair-Strand Bokeh & Studio Replacement
    // -------------------------------------------------------------------------
    if params.has_background() {
        let mut alphas = vec![0.0f32; w * h];
        let mut bg_weights = vec![0.0f32; w * h];
        for y in 0..h {
            let v = y as f32 * inv_h;
            for x in 0..w {
                let u = x as f32 * inv_w;
                let (au, av) = map_uv(u, v);
                let a = analysis.sample_matte(au, av, params.mask);
                alphas[y * w + x] = a;
                bg_weights[y * w + x] = (1.0 - a).clamp(0.0, 1.0);
            }
        }

        // 6a. Clean Solid Backdrop Defects (smooths studio paper creases/dust on bg only)
        if params.bg_clean > 0.5 && (params.bg_mode.is_empty() || params.bg_mode == "original") {
            let clean_k = (params.bg_clean / 100.0).clamp(0.0, 1.0);
            let clean_r = (dim / 55.0).round().clamp(5.0, 32.0) as usize;
            let smooth_bg = background_bokeh_blur(rgba, &bg_weights, w, h, clean_r);
            for y in 0..h {
                for x in min_x..w {
                    let idx = y * w + x;
                    let bw = bg_weights[idx];
                    if bw < 0.08 {
                        continue;
                    }
                    let i = idx * 4;
                    let diff = (rgba[i] as f32 - smooth_bg[i] as f32).abs()
                        + (rgba[i + 1] as f32 - smooth_bg[i + 1] as f32).abs()
                        + (rgba[i + 2] as f32 - smooth_bg[i + 2] as f32).abs();
                    if diff < 95.0 {
                        let keep = 1.0 - diff / 95.0;
                        let mix = clean_k * bw * keep * 0.88;
                        for c in 0..3 {
                            let orig = rgba[i + c] as f32;
                            rgba[i + c] = (orig + (smooth_bg[i + c] as f32 - orig) * mix)
                                .clamp(0.0, 255.0)
                                .round() as u8;
                        }
                    }
                }
            }
        }

        // 6b. Studio Solid or Custom Image Background Replacement
        if let Some(bg_rgb) = studio_bg_rgb(&params.bg_mode) {
            for y in 0..h {
                for x in min_x..w {
                    let idx = y * w + x;
                    let a = alphas[idx];
                    if a >= 0.995 {
                        continue;
                    }
                    let i = idx * 4;
                    for c in 0..3 {
                        let fg = rgba[i + c] as f32;
                        let out = fg * a + bg_rgb[c] * (1.0 - a);
                        rgba[i + c] = out.clamp(0.0, 255.0).round() as u8;
                    }
                }
            }
        } else if params.bg_mode == "custom" {
            if let Some((bg_px, bw, bh)) = custom_bg {
                if bw > 0 && bh > 0 && bg_px.len() == bw as usize * bh as usize * 4 {
                    for y in 0..h {
                        let v = y as f32 * inv_h;
                        for x in min_x..w {
                            let idx = y * w + x;
                            let a = alphas[idx];
                            if a >= 0.995 {
                                continue;
                            }
                            let u = x as f32 * inv_w;
                            let bg_sample = sample_bilinear(bg_px, bw as usize, bh as usize, u, v);
                            let i = idx * 4;
                            for c in 0..3 {
                                let out = rgba[i + c] as f32 * a + bg_sample[c] * (1.0 - a);
                                rgba[i + c] = out.clamp(0.0, 255.0).round() as u8;
                            }
                        }
                    }
                }
            }
        }

        // 6c. AI Hair-Strand Optical Bokeh Blur (halo-free!)
        if params.bg_blur > 0.5 {
            let blur_k = (params.bg_blur / 100.0).clamp(0.0, 1.0);
            let bokeh_r = ((dim / 260.0) * (1.5 + blur_k * 7.5))
                .round()
                .clamp(2.0, 38.0) as usize;
            let bokeh = background_bokeh_blur(rgba, &bg_weights, w, h, bokeh_r);
            for y in 0..h {
                for x in min_x..w {
                    let idx = y * w + x;
                    let bw = bg_weights[idx];
                    if bw <= 0.005 {
                        continue;
                    }
                    let i = idx * 4;
                    let mix = bw * (0.25 + 0.75 * blur_k);
                    for c in 0..3 {
                        let fg = rgba[i + c] as f32;
                        let out = fg + (bokeh[i + c] as f32 - fg) * mix;
                        rgba[i + c] = out.clamp(0.0, 255.0).round() as u8;
                    }
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // Stage 7: Studio Lens Vignette
    // -------------------------------------------------------------------------
    if params.vignette > 0.5 {
        let vk = (params.vignette / 100.0).clamp(0.0, 1.0) * 0.65;
        for y in 0..h {
            let dy = (y as f32 * inv_h - 0.5) * 2.0;
            for x in min_x..w {
                let dx = (x as f32 * inv_w - 0.5) * 2.0;
                let r2 = (dx * dx + dy * dy).min(2.0);
                let atten = (1.0 - smoothstep(0.35, 1.85, r2) * vk).clamp(0.25, 1.0);
                let i = (y * w + x) * 4;
                rgba[i] = (rgba[i] as f32 * atten).round() as u8;
                rgba[i + 1] = (rgba[i + 1] as f32 * atten).round() as u8;
                rgba[i + 2] = (rgba[i + 2] as f32 * atten).round() as u8;
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_portrait() -> (Vec<u8>, PortraitAnalysis) {
        let (w, h) = (64usize, 64usize);
        let mut rgba = vec![0u8; w * h * 4];
        let mut matte = vec![0u8; w * h];
        let mut classes = vec![0u8; w * h];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                let idx = y * w + x;
                // Background: noisy gray studio backdrop
                let bg_noise = if (x + y) % 2 == 0 { 115 } else { 85 };
                rgba[i] = bg_noise;
                rgba[i + 1] = bg_noise;
                rgba[i + 2] = bg_noise;
                rgba[i + 3] = 255;

                // Head region (x: 20..44, y: 12..38)
                if (20..44).contains(&x) && (12..38).contains(&y) {
                    matte[idx] = 255;
                    classes[idx] = 1; // skin
                    rgba[i] = 205;
                    rgba[i + 1] = 158;
                    rgba[i + 2] = 130;
                }
                // Eyes
                if (24..28).contains(&x) && (20..23).contains(&y) {
                    classes[idx] = 4;
                    rgba[i] = 150;
                    rgba[i + 1] = 150;
                    rgba[i + 2] = 150;
                }
                if (36..40).contains(&x) && (20..23).contains(&y) {
                    classes[idx] = 5;
                    rgba[i] = 150;
                    rgba[i + 1] = 150;
                    rgba[i + 2] = 150;
                }
                // Yellowish teeth inside mouth
                if (28..36).contains(&x) && (30..33).contains(&y) {
                    classes[idx] = 11;
                    rgba[i] = 195;
                    rgba[i + 1] = 185;
                    rgba[i + 2] = 140;
                }
                // Lips
                if (27..37).contains(&x) && (29..30).contains(&y) {
                    classes[idx] = 12;
                    rgba[i] = 185;
                    rgba[i + 1] = 120;
                    rgba[i + 2] = 115;
                }
                // Clothing below head with wrinkle stripe
                if (16..48).contains(&x) && (40..62).contains(&y) {
                    matte[idx] = 255;
                    classes[idx] = 16;
                    let fold = if x % 4 < 2 { 155 } else { 130 };
                    rgba[i] = fold;
                    rgba[i + 1] = fold;
                    rgba[i + 2] = fold + 10;
                }
            }
        }
        // Plant one dark acne blemish on cheek (x=25, y=27)
        let b_idx = (27 * w + 25) * 4;
        rgba[b_idx] = 155;
        rgba[b_idx + 1] = 90;
        rgba[b_idx + 2] = 80;

        let analysis = PortraitAnalysis {
            face: Some(FaceRegion {
                x: 20.0 / 64.0,
                y: 12.0 / 64.0,
                w: 24.0 / 64.0,
                h: 26.0 / 64.0,
                confidence: 0.99,
            }),
            landmarks: vec![],
            matte_w: 64,
            matte_h: 64,
            matte,
            parse_w: 64,
            parse_h: 64,
            parse_classes: classes,
            parse_crop: [0.0, 0.0, 1.0, 1.0],
        };
        (rgba, analysis)
    }

    #[test]
    fn blemish_removal_lifts_dark_acne_spot_inside_skin_mask() {
        let (mut rgba, analysis) = synthetic_portrait();
        let before_r = rgba[(27 * 64 + 25) * 4];
        let params = RetouchParams {
            blemish: 90.0,
            ..Default::default()
        };
        apply_portrait_retouch(&mut rgba, 64, 64, &params, &analysis, None).unwrap();
        assert!(rgba[(27 * 64 + 25) * 4] > before_r + 15);
    }

    #[test]
    fn teeth_whitening_brightens_and_neutralizes_yellow_teeth_only() {
        let (mut rgba, analysis) = synthetic_portrait();
        let tooth = (31 * 64 + 31) * 4;
        let bg = (4 * 64 + 4) * 4;
        let bg_before = [rgba[bg], rgba[bg + 1], rgba[bg + 2]];
        let b_before = rgba[tooth + 2];
        let params = RetouchParams {
            teeth_whiten: 100.0,
            ..Default::default()
        };
        apply_portrait_retouch(&mut rgba, 64, 64, &params, &analysis, None).unwrap();
        assert!(rgba[tooth + 2] > b_before + 18);
        assert_eq!([rgba[bg], rgba[bg + 1], rgba[bg + 2]], bg_before);
    }

    #[test]
    fn background_replace_changes_backdrop_while_keeping_subject_intact() {
        let (mut rgba, analysis) = synthetic_portrait();
        let face_px = (25 * 64 + 32) * 4;
        let face_before = [rgba[face_px], rgba[face_px + 1], rgba[face_px + 2]];
        let params = RetouchParams {
            bg_mode: "blue".into(),
            ..Default::default()
        };
        apply_portrait_retouch(&mut rgba, 64, 64, &params, &analysis, None).unwrap();
        // Background corner becomes studio blue
        assert!(rgba[2] > 190 && rgba[0] < 65);
        // Subject skin untouched
        assert_eq!([rgba[face_px], rgba[face_px + 1], rgba[face_px + 2]], face_before);
    }

    #[test]
    fn face_reshape_and_liquify_and_clothing_smooth_work_deterministically() {
        let (mut rgba, analysis) = synthetic_portrait();
        let params = RetouchParams {
            face_slim: 65.0,
            eye_enlarge: 50.0,
            lip_intensity: 75.0,
            lip_color: "crimson".into(),
            cloth_smooth: 90.0,
            bg_blur: 60.0,
            vignette: 40.0,
            liquify: vec![LiquifyStroke {
                from_x: 0.35,
                from_y: 0.45,
                to_x: 0.42,
                to_y: 0.45,
                radius: 0.12,
                strength: 0.6,
            }],
            ..Default::default()
        };
        let orig = rgba.clone();
        apply_portrait_retouch(&mut rgba, 64, 64, &params, &analysis, None).unwrap();
        assert_ne!(rgba, orig);
        // Clothing wrinkle contrast reduced
        let c1 = rgba[(50 * 64 + 24) * 4] as i32;
        let c2 = rgba[(50 * 64 + 26) * 4] as i32;
        assert!((c1 - c2).abs() < 25);
    }
}
