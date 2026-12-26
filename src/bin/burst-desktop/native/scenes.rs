//! Deterministic review fixtures for Rune's debug --snap and --tree commands.
//! Never open a user profile, start transfers, or talk to the network here.
use super::*;
pub(super) fn run() {
    rune::run(AppSpec {
        fonts: view::FONTS,
        scenes: &[
            ("active", active),
            ("stores", |s| s.menu = Some(view::Menu::Extensions)),
            ("settings", |s| s.page = Page::Settings),
            ("picker", |s| {
                s.page = Page::Schedule;
                s.menu = Some(view::Menu::Time);
                s.set("time", "00:03");
            }),
            ("schedule", |s| s.page = Page::Schedule),
            ("history", |s| s.page = Page::History),
            ("welcome", |s| s.dialog = Dialog::Welcome),
            ("extensions", |s| s.dialog = Dialog::Extensions),
            ("connections", |s| {
                active(s);
                s.menu = Some(view::Menu::Connections);
            }),
            ("torrent", |s| {
                s.refresh(vec![json!({"job_id":"example","filename":"Archive","type":"torrent","wait_for_selection":true,"output_path":"C:/Burst-Downloads/Archive","total_size":4096,"selected_size":4096,"files":[{"index":0,"priority":4,"size":4096,"path":"Archive/file.txt"}]})])
            }),
            ("batch", |s| {
                s.dialog = Dialog::Batch;
                s.batch =
                    vec![json!({"filename":"archive.zip","url":"https://example.org/archive.zip"})]
            }),
        ],
        ..AppSpec::new(
            "Burst",
            (1280., 800.),
            || {
                let mut s = init();
                s.settings["THEME_MODE"] = json!(if std::env::var_os("BURST_LIGHT").is_some() {
                    "light"
                } else {
                    "dark"
                });
                s
            },
            view::render,
        )
    });
}
fn active(s: &mut State) {
    let mut interfaces = json!({});
    let mut ips = vec![];
    for (ip, name, speed) in [
        ("192.0.2.1", "Wi-Fi", 11.1),
        ("192.0.2.2", "Ethernet", 18.7),
        ("192.0.2.3", "Phone", 6.8),
    ] {
        s.interfaces.push(json!({"name":name,"ip_address":ip}));
        interfaces[ip] = json!({"speed_mb_s":speed,"ip_address":ip});
        ips.push(ip);
    }
    s.expanded.insert("sample".into());
    for tick in 0..21 {
        let rate = if tick == 0 {
            0.
        } else {
            1. + 0.08 * (tick as f64 * 0.75).sin()
        };
        for (ip, speed) in ips.iter().zip([11.1, 18.7, 6.8]) {
            interfaces[*ip]["speed_mb_s"] = json!(rate * speed);
        }
        s.refresh(vec![json!({"job_id":"sample","filename":"Japan Trip.zip","type":"download","status":"downloading","interface_ips":ips,"interfaces":interfaces,"speed_combined_mb_s":36.58,"progress":0.466,"total_downloaded":156237824,"expected_size":335544320,"eta_s":5})]);
    }
}
