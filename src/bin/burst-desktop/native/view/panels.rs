use super::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate};

fn panel(p: Palette) -> El {
    col()
        .padding(20.)
        .radius(16.)
        .fill(p.panel)
        .border(1., p.line)
        .gap(14.)
}
fn toggle(set: &mut HashSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.into());
    }
}
fn op(id: &str, action: &'static str, glyph: &str, p: Palette) -> El {
    let path = format!("/download/{id}/{action}");
    let id = id.to_owned();
    tool(action, action, glyph, p)
        .size(25., 25.)
        .on_press(move |s: &mut State| {
            if action == "cancel" {
                s.dialog = Dialog::Confirm("Cancel download".into(), id.clone())
            } else {
                s.post(&path, json!({}));
            }
        })
}
fn trace_color(index: usize, p: Palette) -> Color {
    [
        p.orange,
        Color::srgb(0x269fe7),
        Color::srgb(0x16b69d),
        Color::srgb(0x9970d4),
    ][index % 4]
}
fn chart(s: &State, id: &str, ips: &[Value], p: Palette) -> El {
    let Some(samples) = s.traces.get(id) else {
        return el();
    };
    let mut shape = Shape::new().view_box(600., 48.);
    let peak = samples
        .iter()
        .flatten()
        .map(|(_, v)| *v)
        .fold(0.01, f64::max);
    for (index, ip) in ips.iter().enumerate() {
        let mut path = "M0 47".to_string();
        for (i, sample) in samples.iter().enumerate() {
            let speed = sample.iter().find(|(k, _)| ip == k).map_or(0., |(_, n)| *n);
            let x = (60 - samples.len() + i + 1) * 10;
            path += &format!(" L{x} {:.2}", 47. - speed / peak * 36.);
        }
        let color = trace_color(index, p);
        shape = shape
            .fill_svg(&format!("{path} L600 47 Z"), color.alpha(0.075))
            .stroke_svg(&path, 1.35, LineCap::Round, color);
    }
    canvas(shape).w_full().h(48.).mb(15.)
}
pub(super) fn card(s: &State, j: &Value, p: Palette, shared: &HashSet<&str>) -> El {
    let id = val(j, "job_id");
    let paused = j["status"] == "paused";
    let torrent = j["type"] == "torrent";
    let expanded = s.expanded.contains(&id);
    let mut top = row()
        .center_y()
        .gap(6.)
        .child(label(val(j, "filename"), 14., 650., p.ink).truncate())
        .child(
            el().px(6.)
                .h(20.)
                .center()
                .radius(5.)
                .fill(p.orange.alpha(0.13))
                .child(label(
                    val(j, "status").replace('_', " ").to_uppercase(),
                    10.,
                    650.,
                    p.orange,
                )),
        )
        .child(flex())
        .child(
            label(
                format!("{:.2} MB/s", number(j, "speed_combined_mb_s")),
                12.,
                500.,
                p.orange,
            )
            .font(font(12., 500.).family(Family::Named("JetBrains Mono"))),
        );
    if torrent {
        let job = id.clone();
        let dest = val(j, "output_path");
        top = top.child(
            button("files", "Files", false, p).on_press(move |s: &mut State| {
                s.set("torrent_path", &dest);
                if let Some(b) = &s.backend {
                    *b.selected_torrent.lock().unwrap() = Some(job.clone());
                }
                s.dialog = Dialog::Torrent(job.clone());
            }),
        );
    }
    if j["wait_for_selection"] != true {
        top = top.child(if paused {
            op(&id, "resume", "play", p)
        } else {
            op(&id, "pause", "pause", p)
        });
    }
    top = top
        .child(op(&id, "boost", "boost", p).fill(if j["boosted"] == true {
            p.orange.alpha(0.18)
        } else {
            Color::TRANSPARENT
        }))
        .child(op(&id, "cancel", "close", p));
    let ips = list(j, "interface_ips");
    let mut chips = row().center_y().gap(8.);
    for iface in &s.interfaces {
        let ip = val(iface, "ip_address");
        let on = ips.contains(&iface["ip_address"]);
        let speed = if torrent {
            number(&j["speeds"], &ip) / 1048576.
        } else {
            number(&j["interfaces"][&ip], "speed_mb_s")
        };
        let name = val(iface, "name");
        let title = if on {
            format!("{name}  {speed:.1} MB/s")
        } else {
            format!("+ {name}")
        };
        let path = format!(
            "/download/{id}/{}_interface",
            if on { "remove" } else { "add" }
        );
        let c = if on { p.orange } else { p.muted };
        let dot = ips
            .iter()
            .position(|value| value == &ip)
            .map(|i| el().size(6., 6.).radius(3.).fill(trace_color(i, p)))
            .unwrap_or_else(el);
        chips = chips.child(
            click(&ip, &title)
                .h(26.)
                .px(9.)
                .radius(5.)
                .shrink()
                .border(1., c)
                .fill(c.alpha(0.1))
                .gap(5.)
                .child(dot)
                .child(label(title, 11., 500., c).truncate())
                .children(
                    (on && j["status"] == "downloading" && shared.contains(ip.as_str())).then(
                        || {
                            icon("warning", Color::srgb(0xfacc15))
                                .size(12., 12.)
                                .label("Shared with another download")
                        },
                    ),
                )
                .on_press(move |s: &mut State| s.post(&path, json!({"interface_ip":ip}))),
        );
    }
    let key = id.clone();
    chips = chips.child(flex()).child(
        tool(
            "expand",
            "Transfer details",
            if expanded { "up" } else { "down" },
            p,
        )
        .size(25., 25.)
        .on_press(move |s: &mut State| toggle(&mut s.expanded, &key)),
    );
    let mut card = panel(p)
        .key(id.clone())
        .padding(17.)
        .gap(11.)
        .child(top)
        .child(chips);
    if expanded {
        card = card.child(chart(s, &id, &ips, p));
        if j["supports_ranges"] == true {
            let map = &j["chunk_map"];
            let mut cells = row().gap(1.).h(6.);
            let buckets = list(map, "buckets");
            let count = if buckets.is_empty() {
                map["total_chunks"].as_u64().unwrap_or(0) as usize
            } else {
                buckets.len()
            };
            for i in 0..count {
                let done = if buckets.is_empty() {
                    map["chunks"][i.to_string()]["status"] == "COMPLETE"
                } else {
                    number(&buckets[i], "percent") >= 100.
                };
                cells = cells.child(el().grow(1.).fill(if done { p.orange } else { p.line }));
            }
            card = card.child(cells);
        }
    }
    let fraction = number(j, "progress").clamp(0., 1.);
    let track = row()
        .w_full()
        .h(6.)
        .radius(3.)
        .fill(p.raised)
        .child(el().grow(fraction as f32).fill(p.orange).radius(3.))
        .child(el().grow((1. - fraction) as f32));
    let detail = format!(
        "{:.1}% · {} / {}",
        fraction * 100.,
        bytes(number(j, "total_downloaded")),
        bytes(number(j, "expected_size"))
    );
    let eta = j["eta_s"]
        .as_f64()
        .map(|n| format!("{:.0}s", n))
        .unwrap_or_default();
    card.child(track).child(
        row()
            .center_y()
            .child(label(detail, 12., 400., p.ink))
            .child(flex())
            .child(label(eta, 12., 400., p.muted)),
    )
}

fn calendar(s: &State, p: Palette) -> El {
    let today = Local::now().date_naive();
    let chosen = s.field("date").parse::<NaiveDate>().unwrap_or(today);
    let cursor = s
        .field("calendar_cursor")
        .parse::<NaiveDate>()
        .unwrap_or(chosen)
        .max(today);
    let first = cursor.with_day(1).unwrap();
    let mut grid = col().padding(28.).gap(3.).child(
        row()
            .center_y()
            .child(label(first.format("%B %Y").to_string(), 16., 700., p.ink))
            .child(flex())
            .child(if first <= today {
                el().size(32., 32.)
                    .center()
                    .child(icon("left", p.muted.alpha(0.4)))
            } else {
                tool("prev", "Previous month", "left", p).on_press(move |s: &mut State| {
                    s.set(
                        "calendar_cursor",
                        &(first - Months::new(1)).max(today).to_string(),
                    )
                })
            })
            .child(
                tool("next", "Next month", "right", p).on_press(move |s: &mut State| {
                    s.set("calendar_cursor", &(first + Months::new(1)).to_string())
                }),
            ),
    );
    let mut days = row();
    for name in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"] {
        days = days.child(
            el().center()
                .grow(1.)
                .h(34.)
                .child(label(name, 12., 550., p.muted)),
        );
    }
    grid = grid.child(days);
    let start = first - Days::new(first.weekday().num_days_from_sunday() as u64);
    for week in 0..6 {
        let mut r = row();
        for n in 0..7 {
            let date = start + Days::new(week * 7 + n);
            let selected = date == chosen;
            let mut cell = click(&date.to_string(), &date.to_string())
                .size(34., 34.)
                .radius(17.)
                .fill(if selected {
                    p.orange
                } else {
                    Color::TRANSPARENT
                })
                .child(label(
                    date.day().to_string(),
                    13.,
                    500.,
                    if selected {
                        Color::BLACK
                    } else if date < today {
                        p.muted.alpha(0.45)
                    } else {
                        p.ink
                    },
                ));
            if date >= today {
                cell = cell
                    .hover(p.hover)
                    .on_press(move |s: &mut State| s.set("date", &date.to_string()))
                    .on_key(move |s: &mut State, event, tx| {
                        let days = match event.key {
                            rune::Key::Left => -1,
                            rune::Key::Right => 1,
                            rune::Key::Up => -7,
                            rune::Key::Down => 7,
                            _ => return false,
                        };
                        let next = date + chrono::Duration::days(days);
                        if next >= today {
                            let key = next.to_string();
                            s.set("calendar_cursor", &key);
                            tx.focus(&key, true);
                        }
                        true
                    });
            }
            r = r.child(el().grow(1.).center().child(cell));
        }
        grid = grid.child(r);
    }
    grid.child(
        row()
            .mt(12.)
            .gap(10.)
            .child(
                button("today", "Today", false, p)
                    .grow(1.)
                    .h(32.)
                    .on_press(|s: &mut State| s.day(0)),
            )
            .child(
                button("tomorrow", "Tomorrow", false, p)
                    .grow(1.)
                    .h(32.)
                    .on_press(|s: &mut State| s.day(1)),
            ),
    )
}
pub(super) fn schedule(s: &State, p: Palette, width: f32) -> El {
    let compact = width < 820.;
    let gutter = (width * 0.034).clamp(16., 36.);
    let inner = width - 2. * gutter;
    let clock = Local::now();
    let date = s.field("date");
    let today = clock.date_naive().to_string();
    let label_date = if date == today { "Today" } else { &date };
    let time = s.field("time");
    let time_label = chrono::NaiveTime::parse_from_str(&time, "%H:%M")
        .map(|t| t.format("%-I:%M %p").to_string())
        .unwrap_or_else(|_| time.clone());
    let option_width = if compact {
        (inner - 56.) / 3.
    } else {
        (inner - (inner * 0.39) - 74.) / 2.
    };
    let mut options = row().gap(if compact { 8. } else { 16. });
    if compact {
        options = options.child(
            col()
                .grow(1.)
                .gap(8.)
                .child(label("Start date", 13., 550., p.ink))
                .child(field(s, "date", "YYYY-MM-DD", p).fill(p.bg).px(6.)),
        )
    }
    options = options
        .child(
            col()
                .grow(1.)
                .gap(8.)
                .child(label("Start time", 13., 550., p.ink))
                .child(time::field(s, p)),
        )
        .child(
            col()
                .w(option_width)
                .gap(8.)
                .child(label("Repeat", 13., 550., p.ink))
                .child(menus::dropdown(s, p, Menu::Repeat, option_width)),
        );
    let mut form = col()
        .padding(if compact { 18. } else { 28. })
        .child(label("Download link", 13., 550., p.ink).h(20.).mb(7.))
        .child(
            row()
                .fill(p.bg)
                .border(1., p.line)
                .radius(9.)
                .center_y()
                .child(icon("link", p.muted).ml(12.))
                .child(
                    field(s, "schedule_url", "Paste a file URL or magnet link", p)
                        .grow(1.)
                        .px(10.)
                        .border(0., p.bg),
                ),
        )
        .child(label("Save to", 13., 550., p.ink).mt(28.).h(20.).mb(7.))
        .child(folder_field(s, "schedule_path", p, 40.))
        .child(options.mt(30.))
        .child(line(p).mt(28.).mb(18.))
        .child(
            row()
                .center_y()
                .child(label(format!("{label_date} · {time_label}"), 12., 400., p.muted).truncate())
                .child(flex())
                .child(
                    click("schedule-add", "Schedule download")
                        .px(17.)
                        .fill(p.orange)
                        .hover(Color::srgb(0xff8222))
                        .child(icon("calendar", Color::BLACK))
                        .child(label("Schedule download", 13., 600., Color::BLACK))
                        .h(38.)
                        .radius(20.)
                        .on_press(|s: &mut State| s.schedule()),
                ),
        );
    if !compact {
        form = row()
            .child(calendar(s, p).w(inner * 0.39))
            .child(el().w(1.).fill(p.line))
            .child(form.grow(1.))
    }
    let mut body = scroll("schedule")
        .px(gutter)
        .pb(gutter)
        .child(
            row()
                .h(84.)
                .center_y()
                .child(heading("Schedule", p))
                .child(flex())
                .child(icon("clock", p.muted))
                .child(
                    label(
                        clock.format("Local time · %-I:%M %p").to_string(),
                        13.,
                        400.,
                        p.muted,
                    )
                    .ml(8.),
                ),
        )
        .child(form.fill(p.panel).radius(16.).border(1., p.line).mb(26.));
    for (name, entries) in [("Missed", &s.missed), ("Upcoming", &s.schedules)] {
        if name == "Missed" && entries.is_empty() {
            continue;
        }
        let mut h = row()
            .center_y()
            .child(label(name, 16., 650., p.ink).h(24.))
            .child(flex());
        if name == "Missed" {
            h = h.child(
                button("dismiss-all", "Dismiss all", false, p)
                    .on_press(|s: &mut State| s.request("DELETE", "/schedules/missed", json!({}))),
            );
        }
        body = body.child(h.mb(12.));
        if entries.is_empty() {
            body = body
                .child(line(p))
                .child(
                    row()
                        .h(86.)
                        .center()
                        .gap(12.)
                        .child(icon("agenda", p.muted).size(20., 20.))
                        .child(label("No upcoming downloads", 13., 400., p.muted)),
                )
                .child(line(p));
        }
        for item in entries {
            let url = val(item, "url");
            let path = val(item, "output_path");
            let repeat = val(item, "repeat");
            let endpoint = format!("/schedules/{}", val(item, "schedule_id"));
            let r = row()
                .center_y()
                .gap(12.)
                .key(endpoint.clone())
                .child(label(&url, 13., 500., p.ink).truncate().grow(1.))
                .child(label(
                    format!("{} · {repeat}", val(item, "scheduled_time")),
                    12.,
                    500.,
                    p.muted,
                ));
            body = body.child(if name == "Missed" {
                r.child(button("reschedule", "Reschedule", false, p).on_press(
                    move |s: &mut State| {
                        s.set("schedule_url", &url);
                        s.set("schedule_path", &path);
                        s.day(1);
                        s.set("repeat", &repeat);
                    },
                ))
            } else {
                r.child(
                    tool("remove", "Cancel schedule", "close", p)
                        .on_press(move |s: &mut State| s.request("DELETE", &endpoint, json!({}))),
                )
            });
        }
    }
    body
}
fn preference(name: &str, help: &str, p: Palette) -> El {
    let mut text = col()
        .grow(1.)
        .gap(3.)
        .child(label(name, 14., 550., p.ink).wrap());
    if !help.is_empty() {
        text = text.child(label(help, 12., 400., p.muted).wrap())
    }
    text
}
fn folder_field(s: &State, key: &'static str, p: Palette, h: f32) -> El {
    row()
        .h(h)
        .center_y()
        .radius(9.)
        .fill(p.bg)
        .border(1., p.line)
        .child(
            field(s, key, "Choose a folder", p)
                .grow(1.)
                .h(h)
                .py((h - 16.) / 2.)
                .px(12.)
                .border(0., p.line),
        )
        .child(browse(key, p).fill(p.bg).border(0., p.line).mr(4.))
}
pub(super) fn settings(s: &State, p: Palette, width: f32) -> El {
    let compact = width <= 550.;
    let gutter = (width * 0.034).clamp(16., 36.);
    let padding = (width * 0.026).clamp(18., 28.);
    let folder_width = ((width - 2. * (gutter + padding)) * 0.47).clamp(240., 520.);
    let box_style = || {
        col()
            .px(padding + 1.)
            .py(1.)
            .radius(16.)
            .border(1., p.line)
            .fill(p.panel)
    };
    let changed = |key: &str, scale: f64| {
        s.field(key).parse::<f64>().ok() != Some(number(&s.settings, key) / scale)
    };
    let startup = s.startup.unwrap_or(s.settings["START_ON_BOOT"] == true);
    let dirty = startup != (s.settings["START_ON_BOOT"] == true)
        || s.field("default_path") != val(&s.settings, "DOWNLOAD_PATH")
        || ADVANCED
            .iter()
            .any(|(_, k, _, scale, _)| changed(k, *scale));
    let busy = s.pending.contains("/settings") || s.pending.contains("/settings/reset");
    let mut reset = click("reset", "Reset defaults")
        .h(38.)
        .px(if compact { 9. } else { 16. })
        .border(1., p.line)
        .radius(24.)
        .hover(p.hover)
        .child(icon("reset", p.ink).size(14., 14.))
        .child(label("Reset defaults", 13., 500., p.ink));
    let mut save = click("save", "Save changes")
        .h(38.)
        .px(if compact { 10. } else { 17. })
        .radius(24.)
        .fill(if dirty { p.orange } else { p.hover })
        .child(label(
            "Save changes",
            13.,
            600.,
            if dirty { Color::BLACK } else { p.muted },
        ));
    if !busy {
        reset = reset.on_press(|s: &mut State| s.post("/settings/reset", json!({})));
        if dirty {
            save = save.on_press(|s: &mut State| s.save());
        }
    }
    let header = row()
        .center_y()
        .gap(10.)
        .pt(24.)
        .pb(22.)
        .child(if compact {
            label("Settings", 23., 700., p.ink).font(font(23., 700.).tracking(-0.92))
        } else {
            heading("Settings", p).h(38.)
        })
        .child(flex())
        .child(reset)
        .child(save);
    let folder = folder_field(s, "default_path", p, 36.);
    let name = "Default download folder";
    let mut general = box_style()
        .child(if compact {
            col()
                .py(13.)
                .gap(6.)
                .child(label(name, 14., 550., p.ink))
                .child(folder)
        } else {
            row()
                .h(62.)
                .center_y()
                .child(preference(name, "", p))
                .child(folder.w(folder_width))
        })
        .child(line(p))
        .child(
            row()
                .h(62.)
                .center_y()
                .child(preference("Appearance", "", p))
                .child(menus::dropdown(s, p, Menu::Theme, 172.)),
        );
    for (key, title, help) in [
        (
            "START_ON_BOOT",
            "Launch at startup",
            "Start Burst in the background when you sign in.",
        ),
        (
            "CLIPBOARD_MONITOR_ENABLED",
            "Clipboard monitor",
            "Detect download links copied to the clipboard.",
        ),
    ] {
        let on = if key == "START_ON_BOOT" {
            startup
        } else {
            s.settings[key] == true
        };
        general = general.child(line(p)).child(
            row()
                .center_y()
                .min_h(67.)
                .py(13.)
                .gap(14.)
                .child(preference(title, help, p))
                .child(
                    menus::switch(key, title, on, p).on_press(move |s: &mut State| {
                        if key == "START_ON_BOOT" {
                            s.startup = Some(!on)
                        } else {
                            s.post("/settings", json!({"settings":{(key):!on}}))
                        }
                    }),
                ),
        );
    }
    let help = [
        "Larger chunks reduce the number of requests on fast connections.",
        "Smallest chunk Burst can assign to a slower connection.",
        "Limits how much data one connection handles at a time.",
        "How often Burst adjusts the workload based on connection speeds.",
        "A connection below this speed pauses after the grace period.",
        "How long to wait before moving work to faster connections.",
        "How long to wait after losing the connection. Set to 0 to keep trying.",
    ];
    let mut advanced = box_style();
    for group in ["Chunking", "Rebalancing", "Network recovery"] {
        let show = s.advanced.contains(group);
        if group != "Chunking" {
            advanced = advanced.child(line(p))
        }
        let mut summary = click(group, group)
            .h(51.)
            .child(label(group, 14., 550., p.ink));
        if ADVANCED
            .iter()
            .any(|(g, k, _, scale, _)| *g == group && changed(k, *scale))
        {
            summary = summary.child(label("Unsaved", 12., 400., p.muted))
        }
        advanced = advanced.child(
            summary
                .child(flex())
                .child(icon(if show { "up" } else { "down" }, p.muted))
                .on_press(move |s: &mut State| toggle(&mut s.advanced, group)),
        );
        if show {
            for (idx, (_, key, name, _, unit)) in ADVANCED
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, v)| v.0 == group)
            {
                advanced = advanced.child(line(p)).child(
                    row()
                        .center_y()
                        .pl(12.)
                        .py(13.)
                        .gap(12.)
                        .child(preference(name, help[idx], p))
                        .child(
                            row()
                                .w(if compact { 112. } else { 138. })
                                .h(36.)
                                .center_y()
                                .fill(p.bg)
                                .radius(9.)
                                .border(1., p.line)
                                .pr(12.)
                                .child(
                                    field(s, key, name, p)
                                        .grow(1.)
                                        .h(36.)
                                        .py(10.)
                                        .px(12.)
                                        .border(0., p.line),
                                )
                                .child(label(unit, 12., 400., p.muted)),
                        ),
                );
            }
        }
    }
    col().grow(1.).min_w(0.).px(gutter).child(header).child(
        scroll("settings")
            .child(label("General", 16., 650., p.ink).h(24.).mb(12.))
            .child(general)
            .child(label("Advanced", 16., 650., p.ink).mt(26.).h(24.).mb(12.))
            .child(advanced)
            .child(
                label(
                    concat!("Burst ", env!("CARGO_PKG_VERSION"), " · Rust"),
                    12.,
                    400.,
                    p.muted,
                )
                .self_center()
                .mt(24.)
                .mb(36.),
            ),
    )
}
