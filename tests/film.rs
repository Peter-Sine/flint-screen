//! Records the real screen for a moment, so only when asked to:
//! `cargo test --release --test film -- --ignored --nocapture`
use flint_screen::film::*;
use flint_screen::geom::*;
use flint_screen::sink;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[test]
#[ignore = "records the screen"]
fn what_was_asked_for_is_in_the_file() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("film");
    std::fs::create_dir_all(&d).unwrap();
    for (area, fps) in [
        (r(100.0, 100.0, 801.0, 601.0), 30),
        (r(0.0, 0.0, 2560.0, 1392.0), 60),
    ] {
        let files = Files {
            part: d.join("a.part.mp4"),
            whole: d.join("a.whole.mp4"),
            done: d.join("a.mp4"),
            thumb: d.join("a.png"),
            thumb_size: p(200.0, 124.0),
        };
        let shared = Arc::new(Shared::default());
        shared.levels.on[0].store(true, Relaxed);
        let (tx, rx) = channel();
        let first = Arc::new(Mutex::new(None));
        let (s, f) = (shared.clone(), first.clone());
        let t = std::thread::spawn(move || {
            run(p(200.0, 200.0), &s, &rx, || {
                *f.lock().unwrap() = Some(Instant::now());
            })
        });
        // About as long as it takes to choose an area and press Record
        std::thread::sleep(Duration::from_millis(3500));
        let asked = Instant::now();
        let files2 = files.clone();
        tx.send(Order {
            area,
            fps,
            files: files2,
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(3000));
        shared.paused.store(true, Relaxed);
        std::thread::sleep(Duration::from_millis(500));
        shared.paused.store(false, Relaxed);
        std::thread::sleep(Duration::from_millis(1000));
        shared.stop.store(true, Relaxed);
        let stopped = Instant::now();
        let end = t.join().unwrap();
        assert!(matches!(end, End::Done), "{fps}");
        let late = first.lock().unwrap().unwrap() - asked;
        let long = sink::length(&files.done).unwrap();
        println!(
            "first picture after {late:?}, {long} s, saved in {:?}",
            stopped.elapsed()
        );
        assert!(late < Duration::from_millis(400), "{late:?}");
        assert!((long + late.as_secs_f64() - 4.0).abs() < 0.15, "{long}");
        assert!(!files.part.exists() && !files.whole.exists() && files.thumb.exists());
    }
    let _ = std::fs::remove_dir_all(&d);
}
