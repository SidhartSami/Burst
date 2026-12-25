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
fn page(key: &str) -> El {
    scroll(key).px(36.).py(24.).gap(18.)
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
pub(super) fn card(s: &State, j: &Value, p: Palette) -> El {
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
        .child(label(
            format!("{:.2} MB/s", number(j, "speed_combined_mb_s")),
            12.,
            600.,
            p.orange,
        ));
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

pub(super) fn history(s: &State, p: Palette) -> El {
    let mut header = row().center_y().child(heading("History", p)).child(flex());
    if !s.history.is_empty() {
        header = header.child(button("clear", "Clear History", false, p).on_press(
            |s: &mut State| s.dialog = Dialog::Confirm("Clear History".into(), String::new()),
        ));
    }
    let mut list = page("history").child(header);
    if s.history.is_empty() {
        return list.child(
            label("No completed downloads yet.", 13., 400., p.muted)
                .mt(40.)
                .self_center(),
        );
    }
    let mut day = String::new();
    for j in &s.history {
        let stamp = chrono::DateTime::from_timestamp(number(j, "finished_at") as i64, 0)
            .unwrap_or_default()
            .with_timezone(&Local);
        let date = stamp.format("%A, %B %e").to_string();
        if day != date {
            day = date;
            list = list.child(label(&day, 13., 650., p.muted));
        }
        let path = val(j, "output_path");
        let file = path.clone();
        let url = jobs::source(j).to_owned();
        let mut entry = row()
            .key(val(j, "job_id"))
            .center_y()
            .gap(8.)
            .fill(p.panel)
            .radius(12.)
            .padding(14.)
            .child(icon(
                if j["status"] == "completed" {
                    "check"
                } else {
                    "close"
                },
                if j["status"] == "completed" {
                    Color::srgb(0x19ad68)
                } else {
                    p.orange
                },
            ))
            .child(
                col()
                    .grow(1.)
                    .gap(4.)
                    .child(label(val(j, "filename"), 14., 650., p.ink).truncate())
                    .child(label(&path, 12., 400., p.muted).truncate_middle())
                    .child(
                        label(
                            format!(
                                "{}   ·   {}   ·   {}  {}",
                                stamp.format("%H:%M"),
                                bytes(number(j, "total_downloaded")),
                                val(j, "status"),
                                val(j, "error")
                            ),
                            12.,
                            400.,
                            p.muted,
                        )
                        .truncate(),
                    ),
            );
        if j["status"] == "completed" && j["type"] != "torrent" {
            entry = entry
                .child(
                    button("verify", "Verify", false, p).on_press(move |s: &mut State| {
                        s.set("hash", "");
                        s.dialog = Dialog::Verify(file.clone())
                    }),
                )
                .child(
                    button("delete", "Delete", false, p).on_press(move |s: &mut State| {
                        s.dialog = Dialog::Confirm("Delete file".into(), path.clone())
                    }),
                );
        }
        list = list.child(
            entry.child(
                button("again", "Re-download", false, p).on_press(move |s: &mut State| {
                    s.navigate(Page::Active);
                    s.set("url", &url);
                    s.submit();
                }),
            ),
        );
    }
    list
}
fn calendar(s: &State, p: Palette) -> El {
    let today = Local::now().date_naive();
    let chosen = s.field("date").parse::<NaiveDate>().unwrap_or(today);
    let first = chosen.with_day(1).unwrap();
    let mut grid = col().w(290.).gap(6.).child(
        row()
            .center_y()
            .child(label(first.format("%B %Y").to_string(), 16., 700., p.ink))
            .child(flex())
            .child(
                tool("prev", "Previous month", "up", p).on_press(move |s: &mut State| {
                    s.set("date", &(first - Months::new(1)).max(today).to_string())
                }),
            )
            .child(
                tool("next", "Next month", "down", p).on_press(move |s: &mut State| {
                    s.set("date", &(first + Months::new(1)).to_string())
                }),
            ),
    );
    let mut days = row();
    for name in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
        days = days.child(el().center().w(40.).child(label(name, 12., 550., p.muted)));
    }
    grid = grid.child(days);
    let start = first - Days::new(first.weekday().num_days_from_monday() as u64);
    for week in 0..6 {
        let mut r = row();
        for n in 0..7 {
            let date = start + Days::new(week * 7 + n);
            let selected = date == chosen;
            let mut cell = click(&date.to_string(), &date.to_string())
                .size(40., 34.)
                .radius(10.)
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
                    } else if date < today || date.month() != chosen.month() {
                        p.muted.alpha(0.45)
                    } else {
                        p.ink
                    },
                ));
            if date >= today {
                cell = cell
                    .hover(p.hover)
                    .on_press(move |s: &mut State| s.set("date", &date.to_string()));
            }
            r = r.child(cell);
        }
        grid = grid.child(r);
    }
    grid.child(
        row()
            .gap(6.)
            .child(button("today", "Today", false, p).on_press(|s: &mut State| s.day(0)))
            .child(button("tomorrow", "Tomorrow", false, p).on_press(|s: &mut State| s.day(1))),
    )
}
pub(super) fn schedule(s: &State, p: Palette, compact: bool) -> El {
    let mut form = col()
        .grow(1.)
        .gap(12.)
        .child(label("Download link", 13., 600., p.ink))
        .child(field(
            s,
            "schedule_url",
            "Paste a file URL or magnet link",
            p,
        ))
        .child(label("Save to", 13., 600., p.ink))
        .child(
            row()
                .gap(6.)
                .center_y()
                .child(field(s, "schedule_path", "Choose a folder", p).grow(1.))
                .child(browse("schedule_path", p)),
        )
        .child(label("Start date and time", 13., 600., p.ink))
        .child(
            row()
                .gap(8.)
                .child(field(s, "date", "YYYY-MM-DD", p).grow(1.))
                .child(field(s, "time", "HH:MM", p).w(100.)),
        );
    let mut options = row()
        .gap(6.)
        .center_y()
        .child(label("Repeat", 13., 550., p.muted));
    for (v, title) in [("once", "Once"), ("daily", "Daily"), ("weekly", "Weekly")] {
        options = options.child(
            button(v, title, s.field("repeat") == v, p)
                .px(9.)
                .on_press(move |s: &mut State| s.set("repeat", v)),
        );
    }
    form = form.child(options).child(
        button("schedule-add", "Schedule download", true, p)
            .self_end()
            .on_press(|s: &mut State| s.schedule()),
    );
    let mut body = page("schedule")
        .child(
            row()
                .center_y()
                .child(heading("Schedule", p))
                .child(flex())
                .child(label(
                    Local::now().format("Local time · %H:%M").to_string(),
                    13.,
                    500.,
                    p.muted,
                )),
        )
        .child(panel(p).child(if compact {
            form.grow(0.)
        } else {
            row().gap(24.).child(calendar(s, p)).child(form)
        }));
    for (name, entries) in [("Missed", &s.missed), ("Upcoming", &s.schedules)] {
        if name == "Missed" && entries.is_empty() {
            continue;
        }
        let mut h = row()
            .center_y()
            .child(label(name, 18., 650., p.ink))
            .child(flex());
        if name == "Missed" {
            h = h.child(
                button("dismiss-all", "Dismiss all", false, p)
                    .on_press(|s: &mut State| s.request("DELETE", "/schedules/missed", json!({}))),
            );
        }
        body = body.child(h);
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
pub(super) fn settings(s: &State, p: Palette) -> El {
    let mut general = panel(p).child(label("General", 18., 650., p.ink)).child(
        row()
            .center_y()
            .gap(8.)
            .child(label("Default download folder", 13., 550., p.ink).grow(1.))
            .child(field(s, "default_path", "Default download folder", p).grow(1.))
            .child(browse("default_path", p)),
    );
    let mut theme = row()
        .center_y()
        .gap(6.)
        .child(label("Appearance", 13., 550., p.ink))
        .child(flex());
    for (key, title) in [("system", "System"), ("light", "Light"), ("dark", "Dark")] {
        theme = theme.child(
            button(key, title, s.settings["THEME_MODE"] == key, p).on_press(
                move |s: &mut State| s.post("/settings", json!({"settings":{"THEME_MODE":key}})),
            ),
        );
    }
    general = general.child(line(p)).child(theme);
    for (key, title) in [
        ("START_ON_BOOT", "Launch at startup"),
        ("CLIPBOARD_MONITOR_ENABLED", "Clipboard monitor"),
    ] {
        let on = s.settings[key] == true;
        general = general.child(line(p)).child(
            row()
                .center_y()
                .child(label(title, 13., 550., p.ink))
                .child(flex())
                .child(
                    click(key, title)
                        .role("switch")
                        .checked(on)
                        .size(40., 22.)
                        .radius(11.)
                        .fill(if on { p.orange } else { p.line })
                        .child(
                            el().size(16., 16.)
                                .radius(8.)
                                .fill(Color::WHITE)
                                .absolute(if on { 21. } else { 3. }, 3.),
                        )
                        .on_press(move |s: &mut State| {
                            s.post("/settings", json!({"settings":{(key):!on}}))
                        }),
                ),
        );
    }
    let mut advanced = panel(p).child(label("Advanced", 18., 650., p.ink));
    for group in ["Chunking", "Rebalancing", "Network recovery"] {
        let show = s.advanced.contains(group);
        advanced = advanced.child(
            click(group, group)
                .h(36.)
                .child(label(group, 14., 600., p.ink))
                .child(flex())
                .child(icon(if show { "up" } else { "down" }, p.muted))
                .on_press(move |s: &mut State| toggle(&mut s.advanced, group)),
        );
        if show {
            for (_, key, name, _, unit) in ADVANCED.iter().copied().filter(|v| v.0 == group) {
                advanced = advanced.child(
                    row()
                        .center_y()
                        .gap(8.)
                        .child(label(name, 13., 500., p.ink))
                        .child(flex())
                        .child(field(s, key, name, p).w(120.))
                        .child(label(unit, 12., 400., p.muted).w(48.)),
                );
            }
        }
    }
    page("settings")
        .child(heading("Settings", p))
        .child(general)
        .child(advanced)
        .child(
            row()
                .gap(8.)
                .child(
                    button("reset", "Reset defaults", false, p).on_press(|s: &mut State| {
                        s.dialog = Dialog::Confirm("Reset settings".into(), String::new())
                    }),
                )
                .child(flex())
                .child(button("save", "Save changes", true, p).on_press(|s: &mut State| s.save())),
        )
}
