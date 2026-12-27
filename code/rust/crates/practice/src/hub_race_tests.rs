use super::*;
use crate::session::api_impl::SessionHandle;
#[path = "../tests/session_common/mod.rs"]
mod common;

fn hub() -> Arc<Hub> {
    let root = std::env::temp_dir().join(format!("hub-races-{}-{}", std::process::id(), new_token()));
    Hub::new(true, false, root.join("saves"), Images::new(root.join("images")), Arc::new(super::super::api::NoSessions))
}

#[test]
fn stream_seat_and_events_share_one_lock() {
    let h = hub();
    {
        let mut st = h.lock();
        st.tokens.insert("browser".into(), "old-seat".into());
        st.events.push(json!({"id":1,"kind":"log","seat":"old-seat","text":"secret"}));
    }
    let weak = Arc::downgrade(&h);
    h.events_snapshot.set(move || {
        let h = weak.upgrade().unwrap();
        if let Ok(mut st) = h.st.try_lock() {
            // A replacement is allowed only if the snapshot's lock has already been released.
            st.tokens.insert("browser".into(), "new-seat".into());
        }
    });
    let (evs, seat) = h.events_for(0, Duration::ZERO, "browser", false);
    assert_eq!(seat.as_deref(), Some("old-seat"));
    assert_eq!(evs[0]["text"], "secret");
}

#[test]
fn over_removes_autosave_before_unlocking_its_game_check() {
    let h = hub();
    std::fs::create_dir_all(&h.saves).unwrap();
    let mut o = common::opts("adaptive");
    o.compare = false;
    let s: Arc<dyn SessionApi> = Arc::new(SessionHandle(crate::session::Session::new(o).unwrap()));
    {
        let mut st = h.lock();
        st.game_no = 1;
        st.info = Some(s.info());
        st.session = Some(s.clone());
    }
    std::fs::write(h.saves.join(AUTOSAVE), "old").unwrap();
    let weak = Arc::downgrade(&h);
    h.over_added.set(move || {
        let h = weak.upgrade().unwrap();
        if let Ok(mut st) = h.st.try_lock() {
            st.game_no = 2;
            std::fs::write(h.saves.join(AUTOSAVE), "new").unwrap();
        }
    });
    h.process_event(&s, 1, json!({"kind":"over","how":"normal"}));
    assert_eq!(h.lock().game_no, 1, "the game changed between checking over and removing its autosave");
    assert!(!h.saves.join(AUTOSAVE).exists());
    h.quit();
    let _ = std::fs::remove_dir_all(h.saves.parent().unwrap());
}

#[test]
fn hint_requested_while_rewinding_is_refused_even_if_rewind_ends() {
    let h = hub();
    let mut o = common::opts("adaptive");
    o.compare = false;
    let s = crate::session::Session::new(o).unwrap();
    {
        let mut st = h.lock();
        st.game_no = 1;
        st.session = Some(Arc::new(SessionHandle(s.clone())));
        st.rewinding = Some(1);
    }
    let hint = h.hint(Some(&s.deck));
    h.lock().rewinding = None;
    assert_eq!(hint.unwrap_err(), BUSY);
    h.quit();
}
