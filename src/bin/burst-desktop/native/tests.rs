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
        assert!(ui.state.dialog == Dialog::Connections);
    }
}
#[test]
fn batch_rows_are_independent() {
    let mut state = init();
    state.batch = vec![
        json!({"filename":"one","url":"url"}),
        json!({"filename":"two","url":"url"}),
    ];
    state.dialog = Dialog::Batch;
    let mut ui = Ui::new(state, view::render, (1150., 760.), Env::new(true, 1.));
    ui.frame(0.);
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
    click(&mut ui, "clear");
    click(&mut ui, "confirm");
    wait_for(&mut ui, |s| s.history.is_empty());
    assert!(directory.path().join("sample.bin").is_file());
    click(&mut ui, "Settings");
    wait_for(&mut ui, |s| s.pending.is_empty());
    ui.state.set("default_path", "unsaved");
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
