use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};
use velyntora_engine::{document::Document, project, recovery};
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(1);
        let dir = std::env::temp_dir().join(format!(
            "velyntora-recovery-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn journal_preserves_curves_and_two_independent_generations() {
    let dir = Folder::new();
    let path = dir.0.join("draft.vlyrecover");
    let mut d = Document::new(12, 12).unwrap();
    recovery::checkpoint(&d, &path, "Primero").unwrap();
    d.begin();
    d.stroke(2., 2., 9., 9., 2., 0xff0080ff, 1., false, false)
        .unwrap();
    d.end();
    d.curve_action("down", 1., 3., 12., 0., 0xff000000, 2., 1.)
        .unwrap();
    d.curve_action("up", 10., 8., 12., 0., 0xff000000, 2., 1.)
        .unwrap();
    recovery::checkpoint(&d, &path, "México 日本語").unwrap();
    let (restored, title) = recovery::restore(&path).unwrap();
    assert_eq!(title, "México 日本語");
    assert_eq!(project::encode(&restored), project::encode(&d));
    assert_eq!(restored.state.curve, d.state.curve);
    let (previous, title) = recovery::restore(&recovery::previous(&path)).unwrap();
    assert_eq!(title, "Primero");
    assert_eq!(previous.pixel(5, 5), 0xffffffff);
    let mut bad = fs::read(&path).unwrap();
    let last = bad.len() - 8;
    bad[last] ^= 0x20;
    fs::write(&path, &bad).unwrap();
    assert!(recovery::restore(&path).is_err());
    assert!(recovery::restore(&recovery::previous(&path)).is_ok());
}
#[test]
fn background_checkpoint_owns_a_cow_snapshot_while_drawing_continues() {
    let dir = Folder::new();
    let path = dir.0.join("draft.vlyrecover");
    let mut d = Document::new(128, 128).unwrap();
    let job = recovery::start(&d, path.clone(), "Snapshot".into()).unwrap();
    d.begin();
    d.bucket(0, 0, 0xff000000, 0).unwrap();
    d.end();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !recovery::status(job).unwrap() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(d.pixel(0, 0), 0xff000000);
    assert_eq!(recovery::restore(&path).unwrap().0.pixel(0, 0), 0xffffffff);
    assert!(recovery::status(job).is_err());
}
#[test]
fn streaming_project_bytes_match_the_compatible_encoder() {
    let d = Document::new(150, 90).unwrap();
    let mut streamed = vec![];
    project::write_to(&d, &mut streamed).unwrap();
    assert_eq!(streamed.len(), project::encoded_size(&d));
    assert_eq!(streamed, project::encode(&d));
    assert!(project::decode(&streamed).is_ok());
}
