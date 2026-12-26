//! Native desktop. The existing Tokio runtime owns transfers, dialogs and IO.
//! Rune receives immutable snapshots and posts commands to that runtime.
mod commands;
#[cfg(all(debug_assertions, feature = "native-review"))]
mod scenes;
#[cfg(test)]
mod tests;
mod view;
use super::{api, jobs, network};
use burst::download::Error;
use rune::{App, AppHandle, AppSpec, TextEdit, Tx};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};
use tokio::runtime::{Handle, Runtime};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    #[default]
    Active,
    History,
    Schedule,
    Settings,
}
#[derive(Default, Clone, PartialEq, Eq)]
enum Dialog {
    #[default]
    None,
    Welcome,
    Extensions,

    Batch,
    Html,
    Torrent(String),

    Confirm(String, String),
    Limit(String),
}
#[derive(Clone)]
struct Backend {
    engine: jobs::App,
    runtime: Handle,
    window: AppHandle<State>,
    selected_torrent: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

#[derive(Default)]
struct State {
    backend: Option<Backend>,
    page: Page,
    dialog: Dialog,
    collapsed: bool,
    menu: Option<view::Menu>,
    pinned: bool,
    time_digit: Option<(view::time::Part, u32)>,
    startup: Option<bool>,
    fields: HashMap<String, TextEdit>,
    settings: Value,
    history: Vec<Value>,
    verify: Option<String>,
    verification: Option<(String, String, Value)>,
    schedules: Vec<Value>,
    missed: Vec<Value>,
    interfaces: Vec<Value>,
    excluded: HashSet<String>,
    jobs: Vec<Value>,
    expanded: HashSet<String>,
    traces: HashMap<String, VecDeque<Vec<(String, f64)>>>,
    batch: Vec<Value>,
    skipped: HashSet<usize>,
    limits: Value,
    update: Value,
    notice: String,
    paste: String,
    pending: HashSet<String>,
    advanced: HashSet<String>,
}
fn val(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_owned()
}
fn number(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_default()
}
fn list(v: &Value, k: &str) -> Vec<Value> {
    v[k].as_array().cloned().unwrap_or_default()
}
fn init() -> State {
    let mut s = State::default();
    s.apply_settings(serde_json::from_str(include_str!("../defaults.json")).unwrap());
    for key in [
        "url",
        "path",
        "search",
        "hash",
        "limit",
        "torrent_path",
        "schedule_url",
        "date",
        "time",
        "repeat",
        "schedule_path",
    ] {
        s.fields.entry(key.into()).or_default();
    }
    s.reset_date();
    s
}

pub(super) fn run(runtime: &Runtime) -> Result<(), Error> {
    #[cfg(all(debug_assertions, feature = "native-review"))]
    if std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--snap" | "--tree" | "--script" | "--list-scenes"
        )
    }) {
        scenes::run();
        return Ok(());
    }
    let (send, ready) = tokio::sync::oneshot::channel();
    let server = runtime.spawn(super::serve(Some(send)));
    let Ok(engine) = runtime.block_on(ready) else {
        return runtime.block_on(server)?;
    };
    let mut app = App::new(AppSpec {
        fonts: view::FONTS,
        min_size: Some((640., 460.)),
        ..AppSpec::new("Burst", (1150., 760.), init, view::render)
    })
    .titlebar(rune::Titlebar::new(32.).controls(false));
    let minimized = std::env::args().any(|a| a == "--minimized");
    #[cfg(windows)]
    if std::env::var_os("BURST_PROFILE").is_none() {
        app = app.keep_running();
        if minimized {
            app = app.windowless();
        }
    }
    let window = app.handle();
    let backend = Backend {
        engine: engine.clone(),
        window: window.clone(),
        selected_torrent: Default::default(),
        runtime: runtime.handle().clone(),
    };
    let events = engine.events.subscribe();
    let monitor = backend.clone();
    let initial = engine.profile.lock().unwrap().settings.clone();
    let magnet = std::env::args()
        .nth(1)
        .filter(|s| s.starts_with("magnet:?") && s.len() <= 8192);
    let exit = window.clone();
    let server = runtime.spawn(async move {
        let result = server.await;
        exit.quit();
        result
    });
    let app = app.init(move || {
        let mut s = init();
        s.backend = Some(backend.clone());
        s.apply_settings(initial.clone());
        s.get("/history");
        if s.settings["ONBOARDING_COMPLETE"] != true {
            s.dialog = Dialog::Welcome
        }
        if let Some(link) = magnet.as_ref() {
            s.set("url", link);
            if s.dialog == Dialog::None {
                s.submit();
            }
        }
        s
    });
    runtime.spawn(monitor.watch(events));
    app.run();
    engine.shutdown.notify_one();
    runtime.block_on(server)??
}

// A torrent can contain thousands of paths. Copy them only while selecting
// files. Private engine state and request metadata stay on the worker.
fn snapshot(job: &Value, selected: Option<&str>) -> Value {
    let include_files =
        job["wait_for_selection"] == true || selected.is_some_and(|id| job["job_id"] == id);
    Value::Object(
        job.as_object()
            .expect("job object")
            .iter()
            .filter(|(key, _)| !key.starts_with('_') && (key.as_str() != "files" || include_files))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    )
}

impl Backend {
    async fn watch(self, mut events: tokio::sync::broadcast::Receiver<Value>) {
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_interfaces = Vec::new();
        let mut last_schedules = None;
        let mut count = 0u64;
        let mut active = true;
        loop {
            tokio::select! {
                event=events.recv()=>{
                    let Ok(event)=event else {active=true;continue};
                    let data=&event["data"];
                    match event["type"].as_str(){
                        Some("show_window")=>{
                            self.window.open();self.window.show();self.window.focus();
                            let link=val(data,"magnet");
                            if !link.is_empty(){self.window.update(move |s,_|{s.page=Page::Active;s.set("url",&link);s.submit();});}
                        }
                        Some("clipboard_url")=>{
                            let url=val(data,"url");
                            self.window.update(move |s,_|s.paste=url);
                        }
                        Some("new_job"|"scheduled_start")=>{active=true;},
                        Some("transfer_finished")=>{
                            let item=data.clone();
                            self.window.update(move |s,_|{
                                if item["status"]=="failed" {s.notice=format!("{} · {}",val(&item,"filename"),val(&item,"error"));}
                                s.get("/history");
                            });
                        },
                        _=>continue
                    }
                }
                _=tick.tick()=>{
                    if count%10==0{
                        if let Ok(interfaces)=network::interfaces() && interfaces!=last_interfaces {
                            last_interfaces=interfaces.clone();
                            self.window.update(move|s,_|s.interfaces=interfaces);
                        }
                    }
                    if count%40==1{
                        self.window.update_if(|s,_|{
                            if s.menu==Some(view::Menu::Connections){s.post("/speedtest",json!({}));true}else{false}
                        });
                    }
                    if count%120==0 {self.window.update_if(|s,_|s.page==Page::Schedule);}
                    if count%2==0{
                        let next={let p=self.engine.profile.lock().unwrap();(p.schedules.clone(),p.missed.clone())};
                        if last_schedules.as_ref()!=Some(&next){
                            last_schedules=Some(next.clone());
                            self.window.update(move|s,_|{(s.schedules,s.missed)=next;});
                        }
                    }
                    if count%172800==6 && std::env::var_os("BURST_PROFILE").is_none(){
                        self.window.update(|s,_|s.get("/updates"));
                    }
                    count+=1;
                }
            }
            // A new job wakes the subscription. Do not scan completed jobs when idle.
            if !active {
                continue;
            }
            let mut snapshots = Vec::new();
            let handles: Vec<_> = self.engine.jobs.lock().unwrap().values().cloned().collect();
            let selected = self.selected_torrent.lock().unwrap().clone();
            for job in handles {
                let j = job.lock().unwrap();
                if !jobs::terminal(&j) {
                    snapshots.push(snapshot(&j, selected.as_deref()));
                }
            }
            {
                active = !snapshots.is_empty();
                snapshots
                    .sort_by(|a, b| number(a, "started_at").total_cmp(&number(b, "started_at")));
                let selection = self.selected_torrent.clone();
                self.window.update(move |s, _| {
                    s.refresh(snapshots);
                    *selection.lock().unwrap() = match &s.dialog {
                        Dialog::Torrent(id) => Some(id.clone()),
                        _ => None,
                    };
                });
            }
        }
    }
}
#[cfg(windows)]
pub(super) fn report_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    let message: Vec<_> = message.encode_utf16().chain(Some(0)).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            windows_sys::core::w!("Burst"),
            MB_ICONERROR,
        );
    }
}
