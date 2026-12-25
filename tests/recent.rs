use flint::canvas::Gfx;
use flint::geom::*;
use flint::image::Image;
use flint::model::*;
use flint::recent::*;
use std::path::PathBuf;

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
    std::fs::write(d.join("Flint notes.txt"), "x").unwrap();
    for i in 0..8 {
        let name = format!("Flint 2026-12-25 1000{i:02}");
        s.save(shot(&name, picture(300 + i, 100, 77), None));
    }
    s.flush();
    let l = s.list();
    assert_eq!(l.len(), 5);
    assert_eq!(l[0].name, "Flint 2026-12-25 100007");
    assert_eq!(l[0].size, (307, 100));
    assert!(d.join("mine.png").exists() && d.join("Flint notes.txt").exists());
    let left = std::fs::read_dir(d.join("data")).unwrap().count();
    assert_eq!(left, 5, "only the thumbnails of what is left");
    let t = s.thumb(&gfx.wic, &l[0].name, p(200.0, 124.0)).unwrap();
    assert_eq!((t.w, t.h), (200, 65));
    s.remove(&l[0].name);
    s.flush();
    assert_eq!(s.list().len(), 4);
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
    assert!(s.image(&gfx.wic, &a).is_none() && s.list().is_empty());
}
