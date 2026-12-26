use super::*;
use commands::ADVANCED;
use rune::{
    Color, Cursor, Cx, El, LineCap, ScrollSpec, Shape, canvas, col, el, row, text, text_input,
    tok::{Family, TextStyle},
};
mod dialogs;
mod history;
mod menus;
mod panels;
pub(super) mod time;
pub(super) use menus::Menu;
const CHROME: &str = "https://chromewebstore.google.com/detail/burst-download-manager/dgikbcilhfjcdaemdnadnokpmfejhcjb";
const FIREFOX: &str = "https://addons.mozilla.org/en-US/firefox/addon/burst-download-manager/";
const RELEASES: &str = "https://github.com/SidhartSami/Burst/releases/latest";
#[derive(Clone, Copy)]
struct Palette {
    bg: Color,
    rail: Color,
    panel: Color,
    raised: Color,
    hover: Color,
    line: Color,
    ink: Color,
    muted: Color,
    orange: Color,
}
impl Palette {
    fn new(dark: bool) -> Self {
        let c = |a, b| Color::srgb(if dark { a } else { b });
        Self {
            bg: c(0x080808, 0xfbfcfe),
            rail: c(0x101010, 0xedf3f8),
            panel: c(0x151515, 0xffffff),
            raised: c(0x202020, 0xf5f8fc),
            hover: c(0x282828, 0xe6eef6),
            line: c(0x343434, 0xdae1e7),
            ink: c(0xf3f3f3, 0x142337),
            muted: c(0xb6b6b6, 0x465669),
            orange: Color::srgb(0xfc6e00),
        }
    }
}
pub(super) const FONTS: &[&[u8]] = &[
    include_bytes!("../../../../assets/fonts/dmsans.ttf"),
    include_bytes!("../../../../assets/fonts/bricolagegrotesque.ttf"),
    include_bytes!("../../../../assets/fonts/jetbrainsmono.ttf"),
];
fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("DM Sans"))
}
fn label(t: impl Into<String>, size: f32, weight: f32, c: Color) -> El {
    text(t.into()).font(font(size, weight)).color(c)
}
fn flex() -> El {
    el().grow(1.)
}
fn logo(size: f32) -> El {
    static LOGO: std::sync::OnceLock<rune::Pixels> = std::sync::OnceLock::new();
    let pixels = LOGO.get_or_init(|| {
        // Reuse the largest PNG in our multi-resolution icon. The full web
        // logo would decode 1024x1024 pixels on the first frame.
        let icon = include_bytes!("../../../../assets/logo.ico");
        let count = u16::from_le_bytes([icon[4], icon[5]]) as usize;
        let entry = icon[6..]
            .chunks_exact(16)
            .take(count)
            .max_by_key(|e| if e[0] == 0 { 256 } else { e[0] as usize })
            .expect("bundled Burst icon");
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let (w, h, rgba) =
            rune::image::png_rgba_bytes(&icon[offset..offset + len]).expect("bundled Burst logo");
        rune::Pixels::from_rgba(w, h, rgba)
    });
    el().size(size, size).pixels(pixels)
}
fn pick_torrent(_: &mut State, tx: &mut Tx) {
    let options = rune::FileDialogOptions::default().filter("Torrent files", &["torrent"]);
    tx.open_file(options, |s: &mut State, result, _| match result {
        Ok(Some(path)) => {
            s.set("url", &path.to_string_lossy());
            s.submit();
        }
        Ok(None) => {}
        Err(error) => s.notice = error.to_string(),
    });
}
fn icon(name: &str, c: Color) -> El {
    // Lucide 0.469.0 geometry from the original UI. See assets/Lucide-LICENSE.txt.
    let path = match name {
        "shield" => {
            "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"
        }
        "success" => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0Z M9 12l2 2 4-4",
        "error" => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0Z M12 8L12 12 M12 16L12.01 16",
        "wifi" => {
            "M12 20h.01 M2 8.82a15 15 0 0 1 20 0 M5 12.859a10 10 0 0 1 14 0 M8.5 16.429a5 5 0 0 1 7 0"
        }
        "phone" => {
            "M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1 -2 2h-10a2 2 0 0 1 -2 -2v-16a2 2 0 0 1 2 -2Z M12 18h.01"
        }
        "ethernet" => {
            "m15 20 3-3h2a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h2l3 3z M6 8v1 M10 8v1 M14 8v1 M18 8v1"
        }
        "external" => {
            "M15 3h6v6 M10 14 21 3 M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"
        }
        "left" => "m15 18-6-6 6-6",
        "right" => "m9 18 6-6-6-6",
        "menu" => "M4 12L20 12 M4 6L20 6 M4 18L20 18",
        "download" => "M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4 M7 10 12 15 17 10 M12 15L12 3",
        "history" => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5 M12 7v5l4 2",
        "clock" => "M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0Z M12 6 12 12 16 14",
        "settings" => {
            "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0Z"
        }
        "close" => "M18 6L6 18 M6 6L18 18",
        "max" => "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2h-14a2 2 0 0 1 -2 -2v-14a2 2 0 0 1 2 -2Z",
        "min" => "M5 12h14",
        "folder" => {
            "m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"
        }
        "torrent" => {
            "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z M12 10v6 M15 13l-3 3-3-3"
        }
        "pause" => {
            "M15 4h2a1 1 0 0 1 1 1v14a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1v-14a1 1 0 0 1 1 -1Z M7 4h2a1 1 0 0 1 1 1v14a1 1 0 0 1 -1 1h-2a1 1 0 0 1 -1 -1v-14a1 1 0 0 1 1 -1Z"
        }
        "play" => "M6 3 20 12 6 21 6 3Z",
        "up" => "m18 15-6-6-6 6",
        "down" => "m6 9 6 6 6-6",
        "boost" => {
            "M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"
        }
        "connections" => {
            "M21 4L14 4 M10 4L3 4 M21 12L12 12 M8 12L3 12 M21 20L16 20 M12 20L3 20 M14 2L14 6 M8 10L8 14 M16 18L16 22"
        }
        "extensions" => {
            "M15.39 4.39a1 1 0 0 0 1.68-.474 2.5 2.5 0 1 1 3.014 3.015 1 1 0 0 0-.474 1.68l1.683 1.682a2.414 2.414 0 0 1 0 3.414L19.61 15.39a1 1 0 0 1-1.68-.474 2.5 2.5 0 1 0-3.014 3.015 1 1 0 0 1 .474 1.68l-1.683 1.682a2.414 2.414 0 0 1-3.414 0L8.61 19.61a1 1 0 0 0-1.68.474 2.5 2.5 0 1 1-3.014-3.015 1 1 0 0 0 .474-1.68l-1.683-1.682a2.414 2.414 0 0 1 0-3.414L4.39 8.61a1 1 0 0 1 1.68.474 2.5 2.5 0 1 0 3.014-3.015 1 1 0 0 1-.474-1.68l1.683-1.682a2.414 2.414 0 0 1 3.414 0z"
        }
        "link" => "M9 17H7A5 5 0 0 1 7 7h2 M15 7h2a5 5 0 1 1 0 10h-2 M8 12L16 12",
        "warning" => {
            "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3 M12 9v4 M12 17h.01"
        }
        "check" => "M20 6 9 17l-5-5",
        "reset" => "M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8 M3 3v5h5",
        "calendar" => {
            "M8 2v4 M16 2v4 M21 13V6a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h8 M3 10h18 M16 19h6 M19 16v6"
        }
        "agenda" => {
            "M21 7.5V6a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3.5 M16 2v4 M8 2v4 M3 10h5 M17.5 17.5 16 16.3V14 M10 16a6 6 0 1 0 12 0a6 6 0 1 0 -12 0Z"
        }
        _ => return el(),
    };
    canvas(
        Shape::new()
            .view_box(24., 24.)
            .stroke_svg(path, 1.3333, LineCap::Round, c),
    )
    .size(
        if name == "max" { 13. } else { 16. },
        if name == "max" { 13. } else { 16. },
    )
}
fn click(key: &str, title: &str) -> El {
    row()
        .key(key.to_string())
        .label(title.to_string())
        .role("button")
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .center()
        .gap(8.)
}
fn tool(key: &str, title: &str, glyph: &str, p: Palette) -> El {
    click(key, title)
        .size(32., 32.)
        .radius(8.)
        .hover(p.hover)
        .child(icon(glyph, p.muted))
}
fn button(key: &str, title: &str, primary: bool, p: Palette) -> El {
    click(key, title)
        .h(36.)
        .px(16.)
        .radius(10.)
        .border(1., if primary { p.orange } else { p.line })
        .fill(if primary { p.orange } else { p.panel })
        .hover(if primary {
            Color::srgb(0xff8628)
        } else {
            p.hover
        })
        .child(label(
            title,
            13.,
            600.,
            if primary { Color::BLACK } else { p.ink },
        ))
}
fn field(s: &State, key: &str, hint: &str, p: Palette) -> El {
    let id = key.to_owned();
    text_input(&s.fields[key], font(13., 400.))
        .key(id.clone())
        .label(hint.to_owned())
        .placeholder(hint.to_owned(), p.muted)
        .color(p.ink)
        .h(40.)
        .single_line()
        .py(if key == "path" { 8. } else { 12. })
        .px(16.)
        .radius(12.)
        .border(1., p.line)
        .focus_border(p.orange)
        .on_edit(move |s: &mut State| s.fields.get_mut(&id).unwrap())
}
fn browse(key: &'static str, p: Palette) -> El {
    click(&format!("browse-{key}"), "Browse folders")
        .size(32., 32.)
        .radius(10.)
        .border(1., p.line)
        .fill(p.raised)
        .hover(p.hover)
        .child(icon(
            "folder",
            if key == "path" { p.orange } else { p.muted },
        ))
        .on_press(move |_: &mut State, tx: &mut Tx| {
            tx.open_folder(
                rune::FileDialogOptions::default(),
                move |s: &mut State, result, _| match result {
                    Ok(Some(path)) => {
                        let mut value = path.to_string_lossy().into_owned();
                        if matches!(key, "path" | "schedule_path")
                            && !value.ends_with(['/', char::from(92)])
                        {
                            value.push('/');
                        }
                        s.set(key, &value);
                    }
                    Ok(None) => {}
                    Err(error) => s.notice = error.to_string(),
                },
            )
        })
}
fn line(p: Palette) -> El {
    el().h(1.).w_full().fill(p.line)
}
fn bytes(n: f64) -> String {
    let mut value = n;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024. || unit == "TB" {
            return if value.fract() == 0. {
                format!("{value:.0} {unit}")
            } else {
                format!("{value:.1} {unit}")
            };
        }
        value /= 1024.;
    }
    unreachable!()
}
fn titlebar(p: Palette) -> El {
    row()
        .key("titlebar")
        .w_full()
        .h(32.)
        .center_y()
        .window_drag()
        .fill(p.rail)
        .child(
            tool("collapse", "Toggle sidebar", "menu", p)
                .w(48.)
                .on_press(|s: &mut State| s.collapsed = !s.collapsed),
        )
        .child(logo(18.).ml(4.))
        .child(
            label("Burst", 16., 800., p.ink)
                .font(
                    font(16., 800.)
                        .family(Family::Named("Bricolage Grotesque"))
                        .tracking(-0.64),
                )
                .ml(4.),
        )
        .child(flex())
        .child(
            tool("minimize", "Minimize", "min", p)
                .w(46.)
                .on_press(|_: &mut State, tx: &mut Tx| tx.minimize()),
        )
        .child(
            tool("maximize", "Maximize or restore", "max", p)
                .w(46.)
                .on_press(|_: &mut State, tx: &mut Tx| tx.toggle_maximized()),
        )
        .child(
            tool("close", "Close", "close", p)
                .w(46.)
                .hover(Color::srgb(0xb92626))
                .on_press(|_: &mut State, tx: &mut Tx| tx.close_window()),
        )
}
fn sidebar(s: &State, p: Palette, width: f32, dark: bool) -> El {
    let nav = |key: &str, title: &str, glyph: &str, selected: bool| {
        let color = if selected { p.ink } else { p.muted };
        let mut btn = click(key, title)
            .h(36.)
            .px(12.)
            .radius(10.)
            .hover(p.hover)
            .fill(if selected {
                p.ink.alpha(0.08)
            } else {
                Color::TRANSPARENT
            })
            .child(icon(glyph, color));
        if !s.collapsed {
            btn = btn
                .child(label(title, 13., 600., color).ml(4.))
                .child(flex());
        }
        btn
    };
    let mut rail = col()
        .key("rail")
        .w(width)
        .linear_gradient(
            165f32.to_radians(),
            [
                (0., p.rail),
                (0.55, p.rail),
                (1., Color::srgb(if dark { 0x1b1410 } else { 0xf4f2f1 })),
            ],
        )
        .py(12.)
        .px(8.)
        .gap(2.);
    for (page, title, glyph) in [
        (Page::Active, "Active", "download"),
        (Page::History, "History", "history"),
        (Page::Schedule, "Schedule", "clock"),
        (Page::Settings, "Settings", "settings"),
    ] {
        rail = rail.child(
            nav(title, title, glyph, s.page == page)
                .on_press(move |s: &mut State| s.navigate(page)),
        );
    }
    rail.pb(7.).child(flex()).child(line(p).mb(4.)).child(
        col()
            .child(menus::sidebar(s, p, Menu::Extensions))
            .child(menus::sidebar(s, p, Menu::Connections)),
    )
}
fn heading(title: &str, p: Palette) -> El {
    label(title, 30., 700., p.ink)
        .font(font(30., 700.).tracking(-1.2))
        .role("heading")
        .level(1)
        .h(40.)
}
fn scroll(key: &str) -> El {
    col()
        .key(key.to_owned())
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
}
pub(super) fn shared_ips(jobs: &[Value]) -> HashSet<&str> {
    let mut seen = HashSet::new();
    let mut shared = HashSet::new();
    let mut ids = HashSet::new();
    for job in jobs {
        if job["status"] != "downloading" || !ids.insert(job["job_id"].as_str()) {
            continue;
        }
        if let Some(ips) = job["interface_ips"].as_array() {
            for ip in ips.iter().filter_map(Value::as_str) {
                if job["type"] != "torrent"
                    && matches!(
                        job["interfaces"][ip]["status"].as_str(),
                        Some("excluded" | "cancelled" | "disconnected")
                    )
                {
                    continue;
                }
                if !seen.insert(ip) {
                    shared.insert(ip);
                }
            }
        }
    }
    shared
}
fn active(s: &State, p: Palette) -> El {
    let busy = ["/url-type", "/download", "/batch-scan"]
        .iter()
        .any(|k| s.pending.contains(*k));
    let controls = col()
        .fill(p.panel)
        .px(36.)
        .pt(24.)
        .pb(18.)
        .child(heading("Downloads", p))
        .child(
            row()
                .mt(34.)
                .gap(12.)
                .center_y()
                .child(
                    field(s, "url", "Paste a file URL, magnet link or torrent...", p)
                        .grow(1.)
                        .on_submit(|s: &mut State, _: &mut Tx| s.submit()),
                )
                .child(
                    tool("pick", "Open torrent", "torrent", p)
                        .size(42., 40.)
                        .radius(12.)
                        .border(1., p.line)
                        .on_press(pick_torrent),
                )
                .child(
                    click("download", "Download")
                        .h(40.)
                        .w(126.)
                        .radius(20.)
                        .fill(p.orange)
                        .hover(Color::srgb(0xff8222))
                        .child(icon("download", Color::BLACK))
                        .child(label(
                            if busy { "Checking…" } else { "Download" },
                            13.,
                            600.,
                            Color::BLACK,
                        ))
                        .on_press(move |s: &mut State| {
                            if !busy {
                                s.submit()
                            }
                        }),
                ),
        )
        .child(
            row()
                .mt(13.)
                .gap(4.)
                .center_y()
                .child(browse("path", p))
                .child(
                    field(s, "path", "Save to", p)
                        .grow(1.)
                        .h(32.)
                        .px(8.)
                        .border(0., p.panel),
                ),
        );
    let mut list = scroll("queue").px(32.).py(27.).gap(16.);
    if s.jobs.is_empty() {
        list = list.child(
            col()
                .mt(40.)
                .center()
                .gap(8.)
                .child(label("Drop a torrent here", 18., 700., p.ink))
                .child(label(
                    "Or send a download from your browser.",
                    14.,
                    400.,
                    p.muted,
                ))
                .child(
                    row()
                        .mt(12.)
                        .gap(10.)
                        .center()
                        .child(
                            click("enter", "Enter a link")
                                .h(38.)
                                .px(14.)
                                .radius(20.)
                                .fill(p.panel)
                                .hover(p.hover)
                                .border(1., p.line)
                                .child(icon("link", p.orange).size(14., 14.))
                                .child(label("Enter a link", 12., 550., p.ink))
                                .on_press(|_: &mut State, tx: &mut Tx| tx.focus("url", true)),
                        )
                        .child(
                            click("open", "Open torrent")
                                .h(38.)
                                .px(14.)
                                .radius(20.)
                                .fill(p.panel)
                                .hover(p.hover)
                                .border(1., p.line)
                                .child(icon("torrent", p.orange).size(14., 14.))
                                .child(label("Open torrent", 12., 550., p.ink))
                                .on_press(pick_torrent),
                        ),
                ),
        );
    } else {
        list = list.child(
            row()
                .gap(10.)
                .center_y()
                .child(label("ACTIVE DOWNLOADS", 12., 700., p.ink))
                .child(line(p).grow(1.)),
        );
        let shared = shared_ips(&s.jobs);
        for job in &s.jobs {
            list = list.child(panels::card(s, job, p, &shared));
        }
        if !s.history.is_empty() {
            list = list.child(history::recent(s, p));
        }
    }
    col()
        .grow(1.)
        .min_w(0.)
        .child(controls)
        .child(line(p))
        .child(list)
}
pub(super) fn render(s: &State, cx: &mut Cx<State>) -> El {
    let dark = match s.settings["THEME_MODE"].as_str() {
        Some("light") => false,
        Some("dark") => true,
        _ => cx.system_dark(),
    };
    let p = Palette::new(dark);
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(titlebar(p))
        .child(line(p));
    let rail_width = if s.collapsed {
        48.
    } else if cx.window_width() <= 660. {
        136.
    } else {
        200.
    };
    let page = match s.page {
        Page::Active => active(s, p),
        Page::History => history::page(s, p),
        Page::Schedule => panels::schedule(s, p, cx.window_width() - rail_width - 1.),
        Page::Settings => panels::settings(s, p, cx.window_width() - rail_width - 1.),
    };
    if s.update["available"] == true {
        let version = val(&s.update, "version");
        root = root.child(
            row()
                .h(48.)
                .center_y()
                .px(20.)
                .gap(8.)
                .fill(p.panel)
                .child(label(
                    format!("Burst {version} is available"),
                    14.,
                    600.,
                    p.ink,
                ))
                .child(flex())
                .child(
                    button("later", "Later", false, p)
                        .on_press(|s: &mut State| s.update = Value::Null),
                )
                .child(
                    button(
                        "update",
                        if s.update["manual"] == true {
                            "View release"
                        } else {
                            "Update and restart"
                        },
                        true,
                        p,
                    )
                    .on_press(move |s: &mut State| {
                        if s.update["manual"] == true {
                            let _ = open::that_detached(RELEASES);
                        } else {
                            s.post("/updates", json!({"version":version}));
                        }
                    }),
                ),
        );
    }
    root = root.child(
        row()
            .grow(1.)
            .min_h(0.)
            .child(sidebar(s, p, rail_width, dark))
            .child(el().w(1.).fill(p.line))
            .child(page),
    );
    if let Some(menu) = s.menu
        && s.dialog == Dialog::None
    {
        root = root
            .child(menus::popup(s, p, menu, cx.window_height()))
            .on_escape(|s: &mut State, _: &mut Tx| {
                s.menu = None;
                s.pinned = false;
            });
    }
    if s.dialog != Dialog::None {
        root = root.child(dialogs::overlay(s, p, cx.window_height() < 570.));
    }
    let paste = s.notice.is_empty() && !s.paste.is_empty();
    if s.dialog == Dialog::None && (paste || !s.notice.is_empty()) {
        let mut bar = row()
            .absolute(16., 42.)
            .h(42.)
            .px(12.)
            .gap(12.)
            .center_y()
            .radius(10.)
            .fill(p.raised)
            .border(1., p.line)
            .child(
                label(
                    if paste {
                        format!("Link copied · {}", s.paste)
                    } else {
                        s.notice.clone()
                    },
                    13.,
                    500.,
                    p.ink,
                )
                .max_w(410.)
                .truncate(),
            );
        if paste {
            bar = bar.child(
                button("paste", "Use link", true, p).on_press(|s: &mut State| {
                    let url = std::mem::take(&mut s.paste);
                    s.set("url", &url);
                    s.page = Page::Active;
                }),
            );
        }
        root = root.child(bar.child(tool("dismiss", "Dismiss", "close", p).on_press(
            |s: &mut State| {
                s.notice.clear();
                s.paste.clear();
            },
        )));
    }
    root.on_drop_files(|s: &mut State, files, _| {
        if s.dialog != Dialog::None {
            return;
        }
        if let Some(path) = files.iter().find(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("torrent"))
        }) {
            s.navigate(Page::Active);
            s.set("url", &path.to_string_lossy());
            s.submit();
        } else {
            s.notice = "Choose a .torrent file.".into();
        }
    })
}
