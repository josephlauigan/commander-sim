use super::*;
#[path = "../tests/session_common/mod.rs"]
mod common;

#[test]
fn accepted_answer_is_recorded_before_undo_resolves_its_target() {
    let mut o = common::opts("adaptive");
    o.compare = false;
    o.partner = Some("noctis".into());
    let s = Session::new(o).unwrap();
    s.start();
    let mut cursor = 0;
    let next = |cursor: &mut u64| {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let (c, evs) = s.events_after(*cursor, Duration::from_millis(50));
            *cursor = c;
            if let Some(ev) = evs.into_iter().find(|e| e["kind"] == "request") {
                return ev;
            }
            assert!(Instant::now() < end);
        }
    };
    let first = next(&mut cursor);
    let seat = first["seat"].as_str().unwrap().to_string();
    s.answer(&seat, &json!(0));
    let mut ev = next(&mut cursor);
    while ev["seat"] != seat {
        s.answer(ev["seat"].as_str().unwrap(), &json!(0));
        ev = next(&mut cursor);
    }
    let before = s.answers_len();
    assert!(before > 0);
    let (at, reached) = channel();
    let (go, release) = channel();
    s.before_record.set(move || {
        at.send(()).unwrap();
        release.recv_timeout(Duration::from_secs(10)).unwrap();
    });
    s.answer(&seat, &common::simple_answer(&ev["request"]));
    reached.recv_timeout(Duration::from_secs(10)).unwrap();
    let undo = s.clone();
    let undo_seat = seat.clone();
    let h = std::thread::spawn(move || undo.undo(1, &undo_seat));
    let end = Instant::now() + Duration::from_secs(10);
    while !s.st.lock().unwrap().restarting {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    go.send(()).unwrap();
    assert_eq!(h.join().unwrap(), None);
    let replayed = next(&mut cursor);
    assert_eq!(replayed["seat"], seat);
    assert_eq!(s.answers_len(), before, "Undo must target the accepted answer, not the previous answer");
    s.close(Duration::from_secs(10));
    assert!(!s.threads_running());
}
