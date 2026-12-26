use super::*;
use rune::{Align, Side};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(in crate::native) enum Menu {
    Extensions,
    Connections,
    Theme,
    Repeat,
    Time,
}
use Menu::*;
impl Menu {
    fn key(self) -> &'static str {
        match self {
            Extensions => "extensions",
            Connections => "connections",
            Theme => "theme-mode",
            Repeat => "repeat",
            Time => "time",
        }
    }
    fn options(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Theme => &[
                ("system", "System default"),
                ("light", "Light"),
                ("dark", "Dark"),
            ],
            Repeat => &[("once", "Once"), ("daily", "Daily"), ("weekly", "Weekly")],
            _ => &[],
        }
    }
    fn current(self, s: &State) -> String {
        if self == Theme {
            val(&s.settings, "THEME_MODE")
        } else {
            s.field("repeat")
        }
    }
}
pub(super) fn switch(key: &str, name: &str, on: bool, p: Palette) -> El {
    click(key, name)
        .role("switch")
        .checked(on)
        .size(64., 28.)
        .radius(18.)
        .fill(if on { p.orange } else { p.line })
        .child(
            el().size(36., 24.)
                .radius(18.)
                .fill(Color::WHITE)
                .absolute(if on { 26. } else { 2. }, 2.),
        )
}
fn trigger(menu: Menu, name: &str, s: &State, p: Palette) -> El {
    let open = s.menu == Some(menu);
    let mut btn = click(menu.key(), name).on_press(move |s: &mut State| {
        if s.menu == Some(menu) && s.pinned {
            s.menu = None;
            s.pinned = false
        } else {
            s.menu = Some(menu);
            s.pinned = true
        }
    });
    if matches!(menu, Extensions | Connections) {
        btn = btn
            .h(38.)
            .px(10.)
            .radius(10.)
            .hover(p.hover)
            .fill(if open { p.hover } else { Color::TRANSPARENT })
            .on_hover_change(move |s: &mut State, inside, tx| {
                if inside && s.dialog == Dialog::None {
                    if s.menu != Some(menu) {
                        s.menu = Some(menu);
                        s.pinned = false;
                    }
                } else if !inside && s.menu == Some(menu) && !s.pinned && !tx.is_hovered("flyout") {
                    s.menu = None;
                }
            })
            .on_focus_change(move |s: &mut State, on, tx| {
                if on && !tx.is_hovered(menu.key()) && s.dialog == Dialog::None {
                    s.menu = Some(menu);
                    s.pinned = true;
                }
            });
    }
    btn
}
pub(super) fn sidebar(s: &State, p: Palette, menu: Menu) -> El {
    let title = if menu == Connections {
        "Connections"
    } else {
        "Extensions"
    };
    let mut btn = trigger(menu, title, s, p).child(icon(menu.key(), p.ink));
    if !s.collapsed {
        btn = btn
            .child(label(title, 13., 550., p.ink).truncate())
            .child(flex());
        if menu == Connections {
            btn = btn.child(label(
                format!("{}/{}", s.ips().len(), s.interfaces.len()),
                11.,
                450.,
                p.muted,
            ))
        }
        btn = btn.child(icon("up", p.ink).size(14., 14.));
    }
    btn
}
pub(super) fn dropdown(s: &State, p: Palette, menu: Menu, width: f32) -> El {
    let current = menu.current(s);
    let title = menu
        .options()
        .iter()
        .find(|i| i.0 == current)
        .unwrap_or(&menu.options()[0])
        .1;
    trigger(menu, title, s, p)
        .role("combobox")
        .w(width)
        .h(if menu == Theme { 36. } else { 40. })
        .px(12.)
        .radius(9.)
        .fill(p.bg)
        .border(
            1.,
            if s.menu == Some(menu) {
                p.orange
            } else {
                p.line
            },
        )
        .child(label(title, 13., 450., p.ink))
        .child(flex())
        .child(icon("down", p.muted))
}
pub(super) fn browser_icon(chrome: bool, size: f32) -> El {
    use std::sync::OnceLock;
    static CHROME_ICON: OnceLock<rune::Pixels> = OnceLock::new();
    static FIREFOX_ICON: OnceLock<rune::Pixels> = OnceLock::new();
    let (cache, data): (_, &[u8]) = if chrome {
        (
            &CHROME_ICON,
            include_bytes!("../../../../../assets/chrome.png"),
        )
    } else {
        (
            &FIREFOX_ICON,
            include_bytes!("../../../../../assets/firefox.png"),
        )
    };
    let pixels = cache.get_or_init(|| {
        let (w, h, rgba) = rune::image::png_rgba_bytes(data).expect("bundled browser icon");
        rune::Pixels::from_rgba(w, h, rgba)
    });
    el().size(size, size).pixels(pixels)
}
fn extensions(p: Palette) -> El {
    let mut list = col().w(184.).padding(6.).gap(2.);
    for (name, url) in [("Chrome / Edge", CHROME), ("Firefox / Zen", FIREFOX)] {
        list = list.child(
            click(name, name)
                .hover(p.hover)
                .radius(9.)
                .h(54.)
                .px(9.)
                .gap(10.)
                .child(browser_icon(url == CHROME, 24.))
                .child(label(name, 13., 550., p.ink))
                .child(flex())
                .child(icon("external", p.muted).size(14., 14.))
                .on_press(move |s: &mut State| {
                    if let Err(e) = open::that_detached(url) {
                        s.notice = e.to_string()
                    }
                }),
        )
    }
    list
}
fn connections(s: &State, p: Palette, height: f32) -> El {
    let mut list = col()
        .w(382.)
        .px(19.)
        .pt(17.)
        .pb(7.)
        .child(label("Connections", 16., 650., p.ink).h(24.))
        .child(
            label(
                if s.interfaces.is_empty() {
                    "No connections detected"
                } else {
                    "For new downloads"
                },
                13.,
                400.,
                p.muted,
            )
            .mt(2.)
            .h(20.)
            .mb(12.),
        );
    if 82. + 66. * s.interfaces.len() as f32 > height - 108. {
        list = list.h(height - 108.).scroll(ScrollSpec::default());
    }
    let mut interfaces: Vec<_> = s.interfaces.iter().collect();
    interfaces.sort_by_key(|i| s.excluded.contains(&val(i, "ip_address")));
    for i in interfaces {
        let ip = val(i, "ip_address");
        let key = ip.clone();
        let name = val(i, "name");
        let glyph = match name.to_lowercase().as_str() {
            n if n.contains("wi-fi") || n.contains("wifi") || n.contains("wlan") => "wifi",
            "phone" => "phone",
            _ => "ethernet",
        };
        let rate = number(&s.limits, &ip) / 1048576.;
        let speed = number(i, "speed_mb_s");
        let limit = if rate > 0. {
            format!("{rate} MB/s")
        } else {
            "Set limit".into()
        };
        list = list.child(line(p)).child(
            row()
                .key(ip.clone())
                .h(65.)
                .center_y()
                .gap(12.)
                .child(icon(glyph, p.ink))
                .child(
                    col()
                        .grow(1.)
                        .gap(4.)
                        .child(label(&name, 13., 600., p.ink).truncate())
                        .child(label(
                            if speed > 0. {
                                format!("{ip} · {speed:.2} MB/s")
                            } else {
                                ip.clone()
                            },
                            11.,
                            400.,
                            p.muted,
                        )),
                )
                .child(
                    click("limit", &limit)
                        .px(9.)
                        .h(30.)
                        .fill(p.raised)
                        .hover(p.hover)
                        .radius(8.)
                        .child(label(limit, 12., 400., p.ink))
                        .on_press(move |s: &mut State| {
                            s.menu = None;
                            s.pinned = false;
                            s.set(
                                "limit",
                                &if rate > 0. {
                                    rate.to_string()
                                } else {
                                    String::new()
                                },
                            );
                            s.dialog = Dialog::Limit(key.clone());
                        }),
                )
                .child(
                    switch("enable", &name, !s.excluded.contains(&ip), p).on_press(
                        move |s: &mut State| {
                            if !s.excluded.remove(&ip) {
                                if s.ips().len() == 1 {
                                    s.notice = "Keep at least one connection enabled.".into()
                                } else {
                                    s.excluded.insert(ip.clone());
                                }
                            }
                        },
                    ),
                ),
        );
    }
    list
}
pub(super) fn popup(s: &State, p: Palette, menu: Menu, height: f32) -> El {
    let sidebar = matches!(menu, Connections | Extensions);
    let body = match menu {
        Time => time::popup(s, p),
        Connections => connections(s, p, height),
        Extensions => extensions(p),
        Theme | Repeat => {
            let mut list = col().w(if menu == Theme { 172. } else { 160. }).padding(4.);
            for &(key, title) in menu.options() {
                list = list.child(
                    click(key, title)
                        .h(32.)
                        .px(8.)
                        .radius(6.)
                        .hover(p.hover)
                        .child(label(title, 13., 450., p.ink))
                        .child(flex())
                        .child(if menu.current(s) == key {
                            icon("check", p.orange)
                        } else {
                            el()
                        })
                        .on_press(move |s: &mut State| {
                            s.menu = None;
                            s.pinned = false;
                            if menu == Theme {
                                s.post("/settings", json!({"settings":{"THEME_MODE":key}}))
                            } else {
                                s.set("repeat", key)
                            }
                        }),
                )
            }
            list
        }
    };
    body.key("flyout")
        .fill(p.panel)
        .border(1., p.line)
        .radius(if sidebar { 15. } else { 9. })
        .anchored(
            menu.key(),
            if sidebar { Side::Top } else { Side::Bottom },
            Align::Start,
            if sidebar { 0. } else { 3. },
        )
        .on_hover_change(move |s: &mut State, inside, tx| {
            if !inside && s.menu == Some(menu) && !s.pinned && !tx.is_hovered(menu.key()) {
                s.menu = None;
            }
        })
        .on_any_press(move |s: &mut State, _, e, tx| {
            if (e.x < 0. || e.x > e.w || e.y < 0. || e.y > e.h) && !tx.is_hovered(menu.key()) {
                s.menu = None;
                s.pinned = false;
            }
        })
}
