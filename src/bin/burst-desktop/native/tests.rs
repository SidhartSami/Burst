use super::*;
use rune::{Env, Key, KeyEvent, Runtime as Ui};

fn window(w: f32, h: f32, dark: bool) -> Ui<State> {
    let mut ui = Ui::new(init(), view::render, (w, h), Env::new(dark, 1.));
    ui.frame(0.);
    ui
}
fn click(ui: &mut Ui<State>, key: &str) {
    let (x, y) = ui.find(key).unwrap_or_else(|| panic!("Missing {key}"));
    ui.pointer_down(x, y);
    ui.pointer_up(x, y);
    ui.frame(1. / 60.);
}
#[test]
fn navigation_and_typing() {
    for (w, h, dark) in [(1150., 760., true), (640., 460., false)] {
        let mut ui = window(w, h, dark);
        click(&mut ui, "url");
        ui.key(KeyEvent::from(Key::Text(
            "https://example.org/archive.zip".into(),
        )));
        ui.frame(1. / 60.);
        assert_eq!(ui.state.field("url"), "https://example.org/archive.zip");
        for (key, page) in [
            ("History", Page::History),
            ("Schedule", Page::Schedule),
            ("Settings", Page::Settings),
            ("Active", Page::Active),
        ] {
            click(&mut ui, key);
            assert_eq!(ui.state.page, page, "{key} at {w}");
        }
        assert!(ui.state.field("url").ends_with(".zip"));
        click(&mut ui, "collapse");
        assert!(ui.state.collapsed);
        click(&mut ui, "connections");
        assert_eq!(ui.state.menu, Some(view::Menu::Connections));
    }
}
#[test]
fn batch_rows_are_independent() {
    let batch = || {
        let mut state = init();
        state.batch = vec![
            json!({"filename":"one","url":"url"}),
            json!({"filename":"two","url":"url"}),
        ];
        state.dialog = Dialog::Batch;
        let mut ui = Ui::new(state, view::render, (1150., 760.), Env::new(true, 1.));
        ui.frame(0.);
        ui
    };
    for (query, first, second) in [
        ("TWO", false, true),
        ("UrL", true, true),
        ("missing", false, false),
        ("", true, true),
    ] {
        let mut ui = batch();
        click(&mut ui, "search");
        if !query.is_empty() {
            ui.key(KeyEvent::from(Key::Text(query.into())));
        }
        ui.frame(1. / 60.);
        assert_eq!(ui.find("file-0").is_some(), first);
        assert_eq!(ui.find("file-1").is_some(), second);
    }
    let mut ui = batch();
    click(&mut ui, "file-1");
    assert_eq!(ui.state.skipped, HashSet::from([1]));
    click(&mut ui, "all");
    assert!(ui.state.skipped.is_empty());
    click(&mut ui, "none");
    assert_eq!(ui.state.skipped.len(), 2);
}
#[test]
fn onboarding_and_settings() {
    let mut state = init();
    state.dialog = Dialog::Welcome;
    let mut ui = Ui::new(state, view::render, (1150., 760.), Env::new(false, 1.));
    ui.frame(0.);
    click(&mut ui, "get-started");
    assert!(ui.state.dialog == Dialog::Extensions);
    click(&mut ui, "skip");
    assert!(ui.state.dialog == Dialog::None);
    click(&mut ui, "Settings");
    click(&mut ui, "Chunking");
    assert!(ui.state.advanced.contains("Chunking"));
    ui.state.set("BASE_CHUNK_SIZE", "-1");
    ui.state.save();
    assert!(ui.state.notice.contains("Invalid"));
}
#[test]
fn traces_are_bounded_and_cleaned() {
    let mut s = init();
    let job =
        json!({"job_id":"sample","interface_ips":["a"],"interfaces":{"a":{"speed_mb_s":1.25}}});
    for _ in 0..100 {
        s.refresh(vec![job.clone()]);
    }
    assert_eq!(s.traces["sample"].len(), 60);
    s.refresh(vec![]);
    assert!(s.traces.is_empty());
}
#[test]
fn torrent_selection_and_terminal_cleanup() {
    let mut s = init();
    s.refresh(vec![json!({"type":"torrent","job_id":"torrent","wait_for_selection":true,"output_path":"destination","files":[{"index":0,"path":"video/a","priority":4}]})]);
    assert!(s.dialog == Dialog::Torrent("torrent".into()));
    assert_eq!(s.field("torrent_path"), "destination");
    let mut ui = Ui::new(s, view::render, (1150., 760.), Env::new(true, 1.));
    ui.frame(0.);
    assert!(ui.find("item-0").is_some());
    ui.state.refresh(Vec::new());
    assert!(ui.state.dialog == Dialog::None);
}

fn wait_for(ui: &mut Ui<State>, condition: impl Fn(&State) -> bool) {
    for _ in 0..250 {
        ui.frame(0.02);
        if condition(&ui.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!(
        "UI did not settle. Pending {:?}, error {}",
        ui.state.pending, ui.state.notice
    );
}

#[test]
fn download_from_native_input_through_engine_and_verify_history() {
    let directory = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .unwrap();
    let engine = jobs::Manager::open(directory.path().into(), 0).unwrap();
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let url = format!("http://{}/sample.bin", listener.local_addr().unwrap());
    let server = runtime.spawn(async move {
        let router = axum::Router::new().route(
            "/sample.bin",
            axum::routing::get(|| async { "Burst test data" }),
        );
        axum::serve(listener, router).await.unwrap();
    });
    let app = App::new(AppSpec::new("Burst", (1150., 760.), init, view::render));
    let backend = Backend {
        engine: engine.clone(),
        runtime: runtime.handle().clone(),
        window: app.handle(),
        selected_torrent: Default::default(),
    };
    let mut ui = app.headless_runtime((1150., 760.), Env::new(true, 1.));
    ui.state.backend = Some(backend);
    ui.state.interfaces = vec![json!({"ip_address":"127.0.0.1","name":"Loopback"})];
    ui.state.set("path", &directory.path().to_string_lossy());
    ui.frame(0.);
    click(&mut ui, "url");
    ui.key(KeyEvent::from(Key::Text(url)));
    ui.frame(0.016);
    click(&mut ui, "download");
    wait_for(&mut ui, |s| {
        s.pending.is_empty() && directory.path().join("burst_history.json").exists()
    });
    click(&mut ui, "History");
    wait_for(&mut ui, |s| s.history.len() == 1);
    assert_eq!(ui.state.history[0]["status"], "completed");
    assert_eq!(
        std::fs::read(directory.path().join("sample.bin")).unwrap(),
        b"Burst test data"
    );
    click(&mut ui, "verify");
    assert!(ui.find("modal").is_none());
    ui.state.set("hash", &"0".repeat(64));
    click(&mut ui, "verify-now");
    wait_for(&mut ui, |s| s.verification.is_some());
    assert!(ui.find("again").is_some());
    let digest = val(&ui.state.verification.as_ref().unwrap().2, "actual");
    assert_eq!(digest.len(), 64);
    ui.state.set("hash", &digest);
    click(&mut ui, "verify-now");
    wait_for(&mut ui, |s| s.verification.is_some());
    assert_eq!(ui.state.verification.as_ref().unwrap().2["match"], true);
    assert!(ui.find("delete").is_none());
    click(&mut ui, "clear");
    click(&mut ui, "confirm");
    wait_for(&mut ui, |s| s.history.is_empty());
    assert!(directory.path().join("sample.bin").is_file());
    click(&mut ui, "Settings");
    wait_for(&mut ui, |s| s.pending.is_empty());
    ui.state.set("default_path", "unsaved");
    click(&mut ui, "theme-mode");
    click(&mut ui, "light");
    wait_for(&mut ui, |s| s.pending.is_empty());
    assert_eq!(ui.state.settings["THEME_MODE"], "light");
    assert_eq!(ui.state.field("default_path"), "unsaved");
    server.abort();
}

#[test]
fn snapshots_skip_unopened_torrent_lists() {
    let mut item = json!({"job_id":"a","files":[{"path":"one"}],"_private":true,"progress":0.5});
    let summary = snapshot(&item, Some("b"));
    assert!(summary.get("files").is_none());
    assert!(summary.get("_private").is_none());
    assert_eq!(summary["progress"], 0.5);
    assert_eq!(snapshot(&item, Some("a"))["files"], item["files"]);
    item["wait_for_selection"] = true.into();
    assert_eq!(snapshot(&item, None)["files"], item["files"]);
}
#[test]
fn sidebar_hover_pin_and_dismiss() {
    use view::Menu;
    for collapsed in [false, true] {
        let mut ui = window(1150., 760., true);
        ui.state.interfaces = vec![
            json!({"name":"Wi-Fi","ip_address":"192.0.2.1"}),
            json!({"name":"Ethernet","ip_address":"192.0.2.2"}),
        ];
        if collapsed {
            click(&mut ui, "collapse");
        }
        for (key, item, menu) in [
            ("extensions", "Chrome / Edge", Menu::Extensions),
            ("connections", "limit", Menu::Connections),
        ] {
            let (x, y) = ui.find(key).unwrap();
            ui.pointer_move(x, y);
            ui.frame(0.016);
            assert_eq!(ui.state.menu, Some(menu));
            assert!(ui.find("modal").is_none());
            let (a, b) = ui.find(item).unwrap();

            ui.pointer_move(a, b);
            ui.frame(0.016);
            assert_eq!(ui.state.menu, Some(menu), "leaving trigger for popup");
            ui.pointer_move(550., 400.);
            ui.frame(0.016);
            assert_eq!(ui.state.menu, None, "leaving popup");
            ui.pointer_move(x, y);
            ui.frame(0.016);
            click(&mut ui, key);
            ui.pointer_move(550., 400.);
            ui.frame(0.016);
            assert_eq!(ui.state.menu, Some(menu), "pinned");
            ui.pointer_down(550., 400.);
            ui.pointer_up(550., 400.);
            ui.frame(0.016);
            assert_eq!(ui.state.menu, None, "outside press");
            ui.pointer_move(x, y);
            ui.frame(0.016);
            ui.key(KeyEvent::from(Key::Escape));
            ui.frame(0.016);
            assert_eq!(ui.state.menu, None, "escape");
            ui.pointer_move(550., 400.);
            ui.frame(0.016);
        }
    }
}
#[test]
fn dialogs_and_file_drops() {
    let mut ui = window(1150., 760., false);
    let original = ui.state.field("path");
    click(&mut ui, "browse-path");
    assert!(ui.file_dialog().is_some());
    ui.resolve_file_dialog(None).unwrap();
    ui.frame(0.016);
    assert_eq!(ui.state.field("path"), original);
    let dir = tempfile::tempdir().unwrap();
    click(&mut ui, "browse-path");
    ui.resolve_file_dialog(Some(dir.path().into())).unwrap();
    ui.frame(0.016);
    assert_eq!(std::path::Path::new(&ui.state.field("path")), dir.path());
    click(&mut ui, "pick");
    assert!(ui.file_dialog().is_some());
    let picked = dir.path().join("sample.torrent");
    ui.resolve_file_dialog(Some(picked.clone())).unwrap();
    ui.frame(0.016);
    assert_eq!(ui.state.field("url"), picked.to_string_lossy());
    ui.drop_files(vec!["ignored.txt".into()], Some((410., 360.)));
    ui.frame(0.016);
    assert_eq!(ui.state.field("url"), picked.to_string_lossy());
    ui.drop_files(vec!["dropped.torrent".into()], Some((410., 360.)));
    ui.frame(0.016);
    assert_eq!(ui.state.field("url"), "dropped.torrent");
}
#[test]
fn browsing_months_preserves_schedule_until_a_day_is_chosen() {
    use chrono::{Datelike, Local, Months};
    let mut ui = window(1280., 800., true);
    click(&mut ui, "Schedule");
    click(&mut ui, "today");
    let today = Local::now().date_naive();
    let next = today.with_day(1).unwrap() + Months::new(1);
    assert!(ui.find("prev").is_none());
    click(&mut ui, "next");
    assert_eq!(ui.state.field("date"), today.to_string());
    click(&mut ui, "prev");
    assert_eq!(ui.state.field("date"), today.to_string());
    click(&mut ui, "next");
    click(&mut ui, &next.to_string());
    assert_eq!(ui.state.field("date"), next.to_string());
    assert_eq!(ui.state.field("calendar_cursor"), "");
}
#[test]
fn schedule_and_open_settings_controls() {
    for (w, h) in [(1280., 800.), (640., 460.)] {
        let mut ui = window(w, h, true);
        click(&mut ui, "Schedule");
        click(&mut ui, "repeat");
        assert_eq!(ui.state.menu, Some(view::Menu::Repeat));
        click(&mut ui, "weekly");
        assert_eq!(ui.state.field("repeat"), "weekly");
        click(&mut ui, "Settings");
        click(&mut ui, "theme-mode");
        assert!(ui.find("system").is_some());
        ui.key(KeyEvent::from(Key::Escape));
        ui.frame(0.016);
        assert_eq!(ui.state.menu, None);
        click(&mut ui, "START_ON_BOOT");
        assert_eq!(ui.state.startup, Some(false));
        assert_eq!(ui.state.settings["START_ON_BOOT"], true);
    }
}
#[cfg(windows)]
#[test]
fn tray_and_magnet_share_the_show_event() {
    let temp = tempfile::tempdir().unwrap();
    let app = jobs::Manager::open(temp.path().into(), 0).unwrap();
    let mut rx = app.events.subscribe();
    for link in [
        None,
        Some("magnet:?xt=urn:btih:0123456789012345678901234567890123456789"),
    ] {
        super::super::platform::show_link(&app, link).unwrap();
        let event = rx.try_recv().unwrap();
        assert_eq!(event["type"], "show_window");
        assert_eq!(event["data"]["magnet"].as_str(), link);
    }
}
#[test]
fn time_segments_keyboard_and_picker() {
    for (w, h) in [(1280., 800.), (640., 460.)] {
        let mut ui = window(w, h, true);
        ui.state.set("time", "00:03");
        click(&mut ui, "Schedule");
        click(&mut ui, "pick-time");
        assert_eq!(ui.state.menu, Some(view::Menu::Time));
        click(&mut ui, "period-PM");
        assert_eq!(ui.state.field("time"), "12:03");
        click(&mut ui, "minute-04");
        assert_eq!(ui.state.field("time"), "12:04");
        click(&mut ui, "period-AM");
        assert_eq!(ui.state.field("time"), "00:04");
        ui.key(KeyEvent::from(Key::Escape));
        ui.frame(0.016);
        assert_eq!(ui.state.menu, None);
        click(&mut ui, "hour");
        for digit in ["1", "1", "5", "9", "p"] {
            ui.key(KeyEvent::from(Key::Text(digit.into())));
            ui.frame(0.016);
        }
        assert_eq!(ui.state.field("time"), "23:59");
        click(&mut ui, "minute");
        ui.key(KeyEvent::from(Key::Up));
        ui.frame(0.016);
        assert_eq!(ui.state.field("time"), "23:00");
    }
}
#[test]
fn shared_interface_warning_only_counts_live_distinct_jobs() {
    let torrent =
        json!({"job_id":"a","type":"torrent","interface_ips":["x","y"],"status":"downloading"});
    let http = json!({"job_id":"b","interface_ips":["x","y"],"status":"downloading","interfaces":{"x":{"status":"downloading"},"y":{"status":"excluded"}}});
    let paused = json!({"job_id":"c","interface_ips":["y"],"status":"paused"});
    let jobs = [torrent.clone(), torrent, http, paused];
    assert_eq!(view::shared_ips(&jobs), HashSet::from(["x"]));
}
