#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use pk_photo_core::retouch::{
        PortraitAnalysis, RetouchParams, apply_portrait_retouch,
    };
    use pk_photo_core::ultra::{Detector, RUNTIME_DIR};
    use std::time::Instant;

    let out_dir = std::env::args().nth(1).map(std::path::PathBuf::from);
    let dir = std::fs::canonicalize("artifacts/ai")?;
    let _ = RUNTIME_DIR.set(dir.clone());

    let img = image::open(dir.join("sample.jpg"))?.to_rgba8();
    let (w, h) = img.dimensions();
    let rgba = img.as_raw();
    println!("Loaded sample.jpg: {w}x{h} ({} bytes)", rgba.len());

    let t0 = Instant::now();
    let mut detector = Detector::new(&dir, true, false)?;
    detector.warm()?;
    println!("Detector init+warm (gpu={}): {:?}", detector.gpu, t0.elapsed());

    let t = Instant::now();
    let faces = detector.detect(rgba, w, h)?;
    let face = faces.first().cloned().ok_or("No face detected")?;
    println!(
        "UltraFace detect: {:?} face=({:.3},{:.3},{:.3},{:.3}, conf={:.2})",
        t.elapsed(),
        face.x,
        face.y,
        face.w,
        face.h,
        face.confidence
    );

    let t = Instant::now();
    let landmarks = detector.points(rgba, w, h, &face)?;
    println!("PFLD 106 landmarks: {:?} count={}", t.elapsed(), landmarks.len());

    let t = Instant::now();
    let matte = detector.matte(rgba, w, h)?;
    println!("MODNet matting (cold): {:?} {}x{}", t.elapsed(), matte.width, matte.height);
    let t = Instant::now();
    let matte = detector.matte(rgba, w, h)?;
    println!("MODNet matting (warm): {:?}", t.elapsed());

    let t = Instant::now();
    let parsed = detector.parse_face(rgba, w, h, Some(&face))?;
    println!(
        "BiSeNet face parsing (cold): {:?} {}x{} crop={:?}",
        t.elapsed(),
        parsed.width,
        parsed.height,
        parsed.crop
    );
    let t = Instant::now();
    let parsed = detector.parse_face(rgba, w, h, Some(&face))?;
    println!("BiSeNet face parsing (warm): {:?}", t.elapsed());

    let analysis = PortraitAnalysis {
        face: Some(face),
        landmarks,
        matte_w: matte.width,
        matte_h: matte.height,
        matte: matte.alpha,
        parse_w: parsed.width,
        parse_h: parsed.height,
        parse_classes: parsed.classes,
        parse_crop: parsed.crop,
    };

    // Preset 1: Studio Portrait Retouch + Hair-strand Bokeh
    let mut studio = rgba.to_vec();
    let p1 = RetouchParams {
        blemish: 65.0,
        skin_smooth: 55.0,
        skin_whiten: 28.0,
        dark_circles: 50.0,
        contour_3d: 25.0,
        sharpen: 22.0,
        face_slim: 22.0,
        chin_length: 8.0,
        eye_enlarge: 16.0,
        nose_slim: 14.0,
        mouth_smile: 10.0,
        teeth_whiten: 55.0,
        eye_brighten: 42.0,
        lip_intensity: 34.0,
        lip_color: "rose".into(),
        blush: 22.0,
        brow_enhance: 18.0,
        hair_polish: 25.0,
        bg_blur: 65.0,
        cloth_smooth: 55.0,
        vignette: 18.0,
        ..Default::default()
    };
    let t = Instant::now();
    apply_portrait_retouch(&mut studio, w, h, &p1, &analysis, None)?;
    println!("apply_portrait_retouch (Studio Portrait+Bokeh) {w}x{h}: {:?}", t.elapsed());

    // Preset 2: ID Photo Blue Backdrop + Clean Portrait
    let mut id_blue = rgba.to_vec();
    let p2 = RetouchParams {
        blemish: 60.0,
        skin_smooth: 48.0,
        skin_whiten: 22.0,
        dark_circles: 40.0,
        teeth_whiten: 45.0,
        eye_brighten: 30.0,
        cloth_smooth: 60.0,
        bg_mode: "blue".into(),
        ..Default::default()
    };
    let t = Instant::now();
    apply_portrait_retouch(&mut id_blue, w, h, &p2, &analysis, None)?;
    println!("apply_portrait_retouch (ID Blue Backdrop) {w}x{h}: {:?}", t.elapsed());

    if let Some(dir) = out_dir {
        std::fs::create_dir_all(&dir)?;
        // Save side-by-side comparison: Original | Studio Portrait+Bokeh | ID Blue Backdrop
        let mut strip = image::RgbaImage::new(w * 3, h);
        let orig_im = image::RgbaImage::from_raw(w, h, rgba.to_vec()).unwrap();
        let studio_im = image::RgbaImage::from_raw(w, h, studio).unwrap();
        let id_im = image::RgbaImage::from_raw(w, h, id_blue).unwrap();
        image::imageops::overlay(&mut strip, &orig_im, 0, 0);
        image::imageops::overlay(&mut strip, &studio_im, w as i64, 0);
        image::imageops::overlay(&mut strip, &id_im, (w * 2) as i64, 0);
        let path = dir.join("portrait-retouch-compare.png");
        strip.save(&path)?;
        println!("Saved comparison to {}", path.display());
    }

    Ok(())
}
