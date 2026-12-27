use super::*;
use crate::test_sessions as common;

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

#[test]
fn save_holds_session_while_reading_its_tape() {
    let s = Session::new(common::opts("adaptive")).unwrap();
    let weak = Arc::downgrade(&s);
    s.saved_tape.set(move || {
        let s = weak.upgrade().unwrap();
        if let Ok(mut st) = s.st.try_lock() {
            // An answer with an associated tape entry arrives in the unlocked save window.
            st.answers.push(Answer::Pick(0));
            st.answer_seats.push(s.deck.clone());
            s.tape.lock().unwrap().entries.push(TapeEntry { result: Taped::Main(None), work: 0 });
        }
    });
    let saved = s.saved();
    assert_eq!(
        saved["answers"].as_array().unwrap().len(),
        saved["tape"].as_array().unwrap().len(),
        "answer saved without its search results"
    );
    s.close(Duration::ZERO);
}

#[test]
fn panicked_game_keeps_queued_answers_and_is_not_finished() {
    let s = Session::new(common::opts("adaptive")).unwrap();
    {
        let mut st = s.st.lock().unwrap();
        st.answers.push(Answer::Pick(0));
        st.answer_seats.push(s.deck.clone());
        st.replay.push_back((Answer::Pick(1), Some(s.deck.clone())));
        // A replay mismatch in play panics; this is not a normal end.
    }
    let tape = s.tape.clone();
    assert!(
        std::thread::spawn(move || {
            let _t = tape.lock().unwrap();
            panic!("tape failure");
        })
        .join()
        .is_err()
    );
    // launch directly exercises the game-thread panic boundary rather than start's poison preflight.
    s.launch();
    let end = Instant::now() + Duration::from_secs(10);
    while s.threads_running() {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    let saved = s.saved();
    assert_eq!(saved["answers"], json!([0, 1]), "panic lost unreplayed answers");
    assert_eq!(saved["finished"], false, "panic advertised a normal game end");
    assert!(s.review(&s.deck).is_err());
    assert!(!s.busy());
    s.close(Duration::from_secs(1));
    assert!(!s.threads_running());
}

#[test]
fn ordinary_thread_panic_keeps_replay_save_and_allows_undo() {
    let s = Session::new(common::opts("adaptive")).unwrap();
    s.start();
    let mut cursor = 0;
    let end = Instant::now() + Duration::from_secs(10);
    let ev = loop {
        let (c, evs) = s.events_after(cursor, Duration::from_millis(20));
        cursor = c;
        if let Some(ev) = evs.into_iter().find(|e| e["kind"] == "request") {
            break ev;
        }
        assert!(Instant::now() < end);
    };
    let weak = Arc::downgrade(&s);
    s.before_record.set(move || {
        let s = weak.upgrade().unwrap();
        {
            let mut st = s.st.lock().unwrap();
            st.answers.push(Answer::Pick(0));
            st.answer_seats.push(s.deck.clone());
            st.replay.push_back((Answer::Pick(1), Some(s.deck.clone())));
        }
        panic!("ordinary game failure");
    });
    s.answer(ev["seat"].as_str().unwrap(), &json!(0));
    while s.threads_running() {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    let saved = s.saved();
    assert_eq!(saved["answers"], json!([0, 1]));
    assert_eq!(saved["finished"], false);
    assert_eq!(saved["invalid_tape"], false);
    let loaded = Session::load(s.engine.clone(), &saved, true, false).unwrap();
    assert_eq!(loaded.saved()["answers"], saved["answers"]);
    use crate::server::{
        api::{NoSessions, SessionApi},
        hub::Hub,
    };
    use crate::session::api_impl::SessionHandle;
    assert!(SessionHandle(s.clone()).info().failed);
    let root =
        std::env::temp_dir().join(format!("panic-save-{}-{}", std::process::id(), crate::server::hub::new_token()));
    let hub = Hub::new(
        false,
        false,
        root.join("saves"),
        crate::images::Images::new(root.join("images")),
        Arc::new(NoSessions),
    );
    hub.new_game(&json!({"images":false}), Some(Arc::new(SessionHandle(s.clone()))), HashMap::new()).unwrap();
    let name = hub.save().expect("failed games must remain saveable over HTTP");
    assert_eq!(hub.saves_list(false).iter().find(|row| row["name"] == name).unwrap()["finished"], false);
    assert!(!s.busy());
    assert_eq!(s.undo(1, &s.deck), None);
    s.close(Duration::from_secs(10));
    assert!(!s.threads_running());
    hub.shutdown();
    let _ = std::fs::remove_dir_all(root);
}
