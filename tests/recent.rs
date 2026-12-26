use flint_screen::canvas::Gfx;
use flint_screen::geom::*;
use flint_screen::image::Image;
use flint_screen::lang::*;
use flint_screen::model::*;
use flint_screen::recent::*;
use std::path::PathBuf;

static EN: &Texts = Lang::English.texts();

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    d
}
fn picture(w: usize, h: usize, seed: u32) -> Image {
    let px = (0..w * h).map(|i| 0xff000000 | (i as u32).wrapping_mul(seed) & 0xffffff);
    Image {
        w,
        h,
        px: px.collect(),
    }
}
fn shot(name: &str, image: Image, work: Option<Work>) -> Shot {
    Shot {
        name: name.into(),
        image,
        work,
        thumb: p(200.0, 124.0),
    }
}

#[test]
fn keeps_the_newest_and_leaves_other_files_alone() {
    let d = folder("prune");
    let gfx = Gfx::new().unwrap();
    let s = Store::new(d.clone(), 5);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("mine.png"), "x").unwrap();
    std::fs::write(d.join("FlintScreen notes.txt"), "x").unwrap();
    for i in 0..8 {
        let name = format!("FlintScreen 2026-12-25 1000{i:02}");
        s.save(shot(&name, picture(300 + i, 100, 77), None));
    }
    s.flush();
    let l = s.list(EN);
    assert_eq!(l.len(), 5);
    assert_eq!(l[0].name, "FlintScreen 2026-12-25 100007");
    assert_eq!(l[0].size, (307, 100));
    assert!(d.join("mine.png").exists() && d.join("FlintScreen notes.txt").exists());
    let left = std::fs::read_dir(d.join("data")).unwrap().count();
    assert_eq!(left, 5, "only the thumbnails of what is left");
    let t = s.thumb(&gfx.wic, &l[0].name, p(200.0, 124.0)).unwrap();
    assert_eq!((t.w, t.h), (200, 65));
    s.delete(&l[0].name);
    s.flush();
    assert_eq!(s.list(EN).len(), 4);
}

/// Just enough of a video to know how long it is.
fn video(seconds: u32) -> Vec<u8> {
    let part = |name: &[u8], body: &[u8]| {
        let n = (body.len() as u32 + 8).to_be_bytes();
        [&n[..], name, body].concat()
    };
    let mut head = vec![0; 12];
    head.extend(1000u32.to_be_bytes());
    head.extend((seconds * 1000).to_be_bytes());
    head.extend([0; 80]);
    [part(b"ftyp", b"mp42"), part(b"moov", &part(b"mvhd", &head))].concat()
}

#[test]
fn videos_are_kept_and_can_be_brought_back() {
    let d = folder("videos");
    let s = Store::new(d.clone(), 3);
    std::fs::create_dir_all(d.join("data")).unwrap();
    let name = |i| format!("FlintScreen 2026-12-25 1000{i:02}");
    let old = [name(0), name(1), name(2)];
    for n in &old {
        std::fs::write(d.join(format!("{n}.mp4")), video(75)).unwrap();
    }
    // Still being recorded, or not a video at all
    std::fs::write(d.join("data").join(format!("{}.part.mp4", name(3))), "x").unwrap();
    std::fs::write(d.join(format!("{}.mp4", name(4))), "junk").unwrap();
    for i in 10..18 {
        s.save(shot(&name(i), picture(30, 10, 77), None));
    }
    s.flush();
    let l = s.list(EN);
    let videos: Vec<_> = l.iter().filter(|e| e.video.is_some()).collect();
    assert_eq!(
        (l.len(), videos.len()),
        (6, 3),
        "three pictures and all videos"
    );
    assert_eq!(videos[2].video, Some((75, video(75).len() as u64)));
    assert!(s.file(&old[0]).ends_with(format!("{}.mp4", old[0])));
    s.delete(&old[1]);
    s.flush();
    assert_eq!(s.list(EN).len(), 5);
    assert_eq!(s.restore(), Some(old[1].clone()));
    s.flush();
    assert_eq!(s.list(EN), l);
    drop(s);
    std::fs::write(d.join("mine.mp4"), "x").unwrap();
    erase(&d);
    let left = std::fs::read_dir(&d).unwrap().count();
    assert_eq!(left, 1, "only what isn't ours");
}

#[test]
fn pictures_and_annotations_come_back_exactly() {
    let gfx = Gfx::new().unwrap();
    let d = folder("round");
    let s = Store::new(d.clone(), 50);
    let (a, b) = (s.new_name(), s.new_name());
    assert_ne!(a, b, "two in the same second");
    let work = Work {
        source: picture(400, 300, 12345),
        doc: Doc {
            crop: r(10.0, 20.0, 100.0, 50.0),
            objs: vec![Obj {
                tool: Tool::Arrow,
                style: Style::default(),
                geo: Geo::Path(vec![p(20.0, 30.0), p(90.5, 40.0)]),
            }],
        },
        k: 1.5,
    };
    s.save(shot(&a, picture(100, 50, 999), None));
    s.save(shot(&a, picture(100, 50, 998), Some(work.clone())));
    // Closing the program right away loses nothing
    drop(s);
    let s = Store::new(d.clone(), 50);
    assert_eq!(s.image(&gfx.wic, &a), Some(picture(100, 50, 998)));
    assert_eq!(s.work(&gfx.wic, &a), Some(work));
    // Damaged annotations: the finished picture can still be edited
    std::fs::write(d.join("data").join(format!("{a}.txt")), "junk").unwrap();
    let w = s.work(&gfx.wic, &a).unwrap();
    assert_eq!((w.source, w.doc.objs.len()), (picture(100, 50, 998), 0));
    std::fs::write(s.file(&a), "not a png").unwrap();
    assert!(s.image(&gfx.wic, &a).is_none() && s.list(EN).is_empty());
}

#[test]
fn deleted_ones_come_back_until_the_program_ends() {
    let d = folder("undo");
    let gfx = Gfx::new().unwrap();
    let s = Store::new(d.clone(), 50);
    let name = |i| format!("FlintScreen 2026-12-25 1000{i:02}");
    let work = Work {
        source: picture(40, 30, 5),
        doc: Doc {
            crop: r(0.0, 0.0, 20.0, 10.0),
            objs: vec![],
        },
        k: 1.0,
    };
    for i in 0..30 {
        s.save(shot(&name(i), picture(20, 10, i), Some(work.clone())));
    }
    s.flush();
    let before = s.list(EN);
    s.delete(&name(3));
    s.delete(&name(7));
    s.flush();
    assert_eq!((s.list(EN).len(), s.deleted()), (28, 2));
    // A new one meanwhile does no harm
    s.save(shot(&name(40), picture(20, 10, 1), None));
    assert_eq!(s.restore(), Some(name(7)), "the last one first");
    assert_eq!(s.restore(), Some(name(3)));
    assert_eq!(s.restore(), None);
    s.flush();
    assert_eq!(s.list(EN)[1..], before, "in their old places");
    assert_eq!(s.image(&gfx.wic, &name(3)), Some(picture(20, 10, 3)));
    assert_eq!(s.work(&gfx.wic, &name(3)), Some(work), "with annotations");
    // There is a limit to what can be brought back, and nothing outlives the program
    (0..25).for_each(|i| s.delete(&name(i)));
    s.flush();
    assert_eq!(s.deleted(), 20);
    let kept = std::fs::read_dir(d.join("deleted")).unwrap().count();
    assert_eq!(kept, 21, "20 pictures and the data folder");
    drop(s);
    assert!(!d.join("deleted").exists());
    assert_eq!(Store::new(d, 50).list(EN).len(), 6);
}
