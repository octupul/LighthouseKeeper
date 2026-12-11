//! Opt-in camera check. Frames are not displayed or saved.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use lighthouse_keeper::{camera, MotionDetector};
    use std::time::{Duration, Instant};

    let cameras = camera::devices()?;
    let selected = cameras.first().ok_or("No camera found")?;
    let mut capture = camera::Capture::open(&selected.id)?;
    let (width, height) = capture.dimensions();
    println!("Camera: {} ({width}x{height})", selected.name);
    let mut detector = MotionDetector::new(2.0).map_err(|error| format!("{error:?}"))?;
    let start = Instant::now();
    for _ in 0..15 {
        let next = Instant::now() + Duration::from_millis(200);
        detector
            .process(&capture.sample()?)
            .map_err(|error| format!("{error:?}"))?;
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    drop(capture);
    println!(
        "Processed and released 15 frames in {:.1}s.",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The camera probe currently supports Windows only.");
    std::process::exit(1);
}
