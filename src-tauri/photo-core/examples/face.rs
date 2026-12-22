#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use pk_photo_core::ultra::Detector;
    use std::time::Instant;
    let dir = std::fs::canonicalize("artifacts/ai")?;
    let img = image::open(std::env::args().nth(1).ok_or("expected JPEG")?)?
        .resize(640, 640, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let gpu = std::env::args().nth(2).as_deref() == Some("gpu");
    use pk_photo_core::ultra::local_memory;
    println!("before {:?}", local_memory());
    let start = Instant::now();
    let mut d = std::thread::spawn(move || {
        let mut d =
            Detector::new(&std::fs::canonicalize("artifacts/ai").unwrap(), gpu, false).unwrap();
        d.warm().unwrap();
        d
    })
    .join()
    .unwrap();
    println!("gpu={gpu} init {:?}", start.elapsed());
    println!("warm {:?}", local_memory());
    let start = Instant::now();
    let faces = d.detect(&img, img.width(), img.height())?;
    println!("frame {:?}", img.dimensions());
    let face = faces.first().ok_or("No face in sample")?;
    let pts = d.points(&img, img.width(), img.height(), face)?;
    assert_eq!(pts.len(), 106);
    println!("first {:?} {:?}", start.elapsed(), faces.first());
    assert!(!faces.is_empty());
    let mut times = vec![];
    let mut points = vec![];
    for i in 0..105 {
        let t = Instant::now();
        let result = d.detect(&img, img.width(), img.height())?;
        let pt = Instant::now();
        let landmarks = d.points(&img, img.width(), img.height(), &result[0])?;
        let elapsed = t.elapsed();
        if i >= 5 {
            points.push(pt.elapsed());
        }
        assert_eq!(landmarks.len(), 106);
        assert_eq!(result.len(), faces.len());
        if i >= 5 {
            times.push(elapsed)
        }
    }
    points.sort();
    println!(
        "points {:?} p95 {:?}, resident {:?}",
        points[49],
        points[94],
        local_memory()
    );
    times.sort();
    println!("median {:?} p95 {:?}", times[49], times[94]);
    assert!(d.detect(&vec![0; 640 * 480 * 4], 640, 480)?.is_empty());
    drop(d);
    println!("after drop {:?}", local_memory());
    let mut d = Detector::new(&dir, gpu, true)?;
    d.detect(&img, img.width(), img.height())?;
    d.points(&img, img.width(), img.height(), face)?;
    let profile = d.point_profile()?.unwrap();
    let path = d.finish_profile()?;
    let events = std::fs::read_to_string(&path)?;
    let provider = if gpu {
        "DmlExecutionProvider"
    } else {
        "CPUExecutionProvider"
    };
    assert!(events.contains(provider));
    assert!(std::fs::read_to_string(profile)?.contains(provider));
    println!("{provider} {path}");
    Ok(())
}
