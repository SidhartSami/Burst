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
fn font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(Family::Named("DM Sans, Segoe UI, sans-serif"))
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
    let path = match name {
        "shield" => "M12 2L21 6V12Q21 18 12 22Q3 18 3 12V6Z",
        "success" => "M22 12a10 10 0 1 1 -20 0a10 10 0 1 1 20 0 M7 12l3 3 7-7",
        "error" => "M22 12a10 10 0 1 1 -20 0a10 10 0 1 1 20 0 M12 7v6M12 17h.1",
        "wifi" => "M2 9Q12 1 22 9M5 13Q12 7 19 13M8 17Q12 13 16 17M12 20h.1",
        "phone" => "M7 2H17Q19 2 19 4V20Q19 22 17 22H7Q5 22 5 20V4Q5 2 7 2M12 18h.1",
        "ethernet" => "M2 5H22V17H17L15 20H9L7 17H2ZM6 9V12M10 9V12M14 9V12M18 9V12",
        "external" => "M10 5H4V20H19V14M14 3H21V10M21 3L11 13",
        "left" => "M15 6L9 12L15 18",
        "right" => "M9 6L15 12L9 18",
        "menu" => "M4 6h16M4 12h16M4 18h16",
        "download" => "M12 3v12m-5-5 5 5 5-5M3 15v4q0 2 2 2h14q2 0 2-2v-4",
        "history" => "M3 11a9 9 0 1 1 1 6M3 4v7h6M12 7v5l4 2",
        "clock" => "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2",
        "settings" => {
            "M9 3h6l1 3 3 1 2 4-2 2 1 4-4 3-3-1-3 2-4-2-1-3-3-2 1-5 3-1 1-3Z M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0"
        }
        "close" => "M6 6l12 12M6 18 18 6",
        "max" => "M5 5h14v14H5Z",
        "min" => "M4 12h16",
        "folder" => "M3 18V6q0-2 2-2h5l3 3h7q2 0 2 2v2M3 19h16l3-8H6Z",
        "torrent" => "M2 6q0-2 2-2h6l3 3h7q2 0 2 2v10q0 1-2 1H4q-2 0-2-2ZM12 10v7m-3-3 3 3 3-3",
        "pause" => "M7 5h3v14H7ZM14 5h3v14h-3Z",
        "play" => "M6 4l14 8-14 8Z",
        "up" => "M6 15l6-6 6 6",
        "down" => "M6 9l6 6 6-6",
        "boost" => "M13 2 3 14h8l-1 8 11-13h-9Z",
        "connections" => "M3 6h4m4 0h10M3 17h10m4 0h4M9 3v6m6 5v6",
        "extensions" => {
            "M4 5h5a3 3 0 1 1 6 0h4v5a3 3 0 1 1 0 6v4h-5a3 3 0 0 0-6 0H4v-5a3 3 0 0 0 0-6Z"
        }
        "link" => "M9 15l6-6m-5 0 4-4a4 4 0 0 1 6 6l-4 4m-2 0-4 4a4 4 0 0 1-6-6l4-4",
        _ => "M4 12l5 5L20 6",
    };
    canvas(
        Shape::new()
            .view_box(24., 24.)
            .stroke_svg(path, 1.45, LineCap::Round, c),
    )
    .size(16., 16.)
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
        .child(label("Burst", 16., 800., p.ink).ml(6.))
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
fn sidebar(s: &State, p: Palette) -> El {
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
        .w(if s.collapsed { 60. } else { 200. })
        .fill(p.rail)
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
    label(title, 30., 750., p.ink)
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
        for job in &s.jobs {
            list = list.child(panels::card(s, job, p));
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
    let page = match s.page {
        Page::Active => active(s, p),
        Page::History => history::page(s, p),
        Page::Schedule => panels::schedule(
            s,
            p,
            cx.window_width() - if s.collapsed { 61. } else { 201. },
        ),
        Page::Settings => panels::settings(
            s,
            p,
            cx.window_width() - if s.collapsed { 61. } else { 201. },
        ),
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
            .child(sidebar(s, p))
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
