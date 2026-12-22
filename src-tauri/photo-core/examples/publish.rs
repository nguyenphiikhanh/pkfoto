// Benchmark just the final file publication step with an already encoded JPEG.
use pk_photo_core::{publish, subfolder};
use std::{env, fs, path::PathBuf, time::Instant};

fn main() {
    let mut args = env::args_os().skip(1);
    let source = PathBuf::from(args.next().expect("sample JPEG"));
    let dir = PathBuf::from(args.next().expect("empty test directory"));
    let sample = fs::read(source).unwrap();
    let start = Instant::now();
    for i in 0..24 {
        publish(
            &subfolder(&dir).unwrap(),
            &format!("Ảnh {i}"),
            &sample,
            Some("jpg"),
        )
        .unwrap();
    }
    println!("{}", start.elapsed().as_secs_f64() * 1000.);
}
