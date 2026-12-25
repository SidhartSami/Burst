use super::*;

fn close(s: &mut State, _: &mut Tx) {
    s.dialog = Dialog::None;
}
fn cancel(p: Palette) -> El {
    button("cancel", "Cancel", false, p).on_press(close)
}
fn finish(s: &mut State) {
    s.dialog = Dialog::None;
    s.post(
        "/settings",
        json!({"settings":{"ONBOARDING_COMPLETE":true}}),
    );
    if jobs::torrent(&s.field("url")) {
        s.submit();
    }
}
fn browsers(p: Palette, onboarding: bool) -> El {
    let mut buttons = col().gap(12.);
    for (title, link) in [
        ("Add to Chrome / Edge", CHROME),
        ("Add to Firefox / Zen", FIREFOX),
    ] {
        buttons = buttons.child(button(title, title, false, p).h(48.).on_press(
            move |s: &mut State| {
                if let Err(e) = open::that_detached(link) {
                    s.notice = e.to_string();
                }
                if onboarding {
                    finish(s)
                } else {
                    s.dialog = Dialog::None
                }
            },
        ));
    }
    buttons
}
fn welcome(s: &State, p: Palette, compact: bool) -> El {
    let first = s.dialog == Dialog::Welcome;
    let title = if first {
        "Welcome to Burst"
    } else {
        "Download faster from your browser"
    };
    let copy = if first {
        "The download manager that uses all your connections at once."
    } else {
        "Choose your browser to install the optional extension. Keep Burst open, then right-click a link and choose “Download with Burst”."
    };
    let mut content = col()
        .w(480.)
        .max_w_full()
        .gap(16.)
        .child(
            logo(if compact { 64. } else { 120. })
                .self_center()
                .mb(if compact { 0. } else { 24. }),
        )
        .child(
            label(title, if compact { 24. } else { 32. }, 800., p.ink)
                .wrap()
                .self_center(),
        )
        .child(
            label(copy, 16., 400., p.muted)
                .wrap()
                .mb(if compact { 4. } else { 24. }),
        );
    if first {
        content = content.child(
            button("get-started", "Get Started →", true, p)
                .h(52.)
                .on_press(|s: &mut State| s.dialog = Dialog::Extensions),
        );
    } else {
        content = content.child(browsers(p, true)).child(
            button("skip", "Skip for now", false, p)
                .self_center()
                .on_press(finish),
        );
    }
    col()
        .key("onboarding")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .fill(p.bg)
        .center()
        .child(content)
}
fn connections(s: &State, p: Palette) -> El {
    let mut list = col()
        .gap(10.)
        .child(label("For new downloads", 13., 400., p.muted));
    for i in &s.interfaces {
        let ip = val(i, "ip_address");
        let key = ip.clone();
        let enabled = !s.excluded.contains(&ip);
        let rate = number(&s.limits, &ip) / 1048576.;
        let limit = if rate > 0. {
            format!("{rate} MB/s")
        } else {
            "Set limit".into()
        };
        list = list.child(line(p)).child(
            row()
                .key(ip.clone())
                .center_y()
                .gap(8.)
                .child(
                    col()
                        .grow(1.)
                        .child(label(val(i, "name"), 14., 600., p.ink).truncate())
                        .child(label(
                            format!("{} · {:.2} MB/s", ip, number(i, "speed_mb_s")),
                            12.,
                            400.,
                            p.muted,
                        )),
                )
                .child(
                    button("limit", &limit, false, p).on_press(move |s: &mut State| {
                        s.set("limit", &rate.to_string());
                        s.dialog = Dialog::Limit(key.clone());
                    }),
                )
                .child(
                    button("enable", if enabled { "On" } else { "Off" }, enabled, p).on_press(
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
    list.child(
        button("speed", "Test speeds", false, p)
            .on_press(|s: &mut State| s.post("/speedtest", json!({}))),
    )
}
fn batch(s: &State, p: Palette) -> El {
    let query = s.field("search").to_lowercase();
    let mut list = scroll("links").gap(4.);
    for (i, item) in s.batch.iter().enumerate() {
        let url = val(item, "url");
        let name = val(item, "filename");
        if !query.is_empty()
            && !name.to_lowercase().contains(&query)
            && !url.to_lowercase().contains(&query)
        {
            continue;
        }
        let selected = !s.skipped.contains(&i);
        list = list.child(
            click(&format!("file-{i}"), &name)
                .role("checkbox")
                .checked(selected)
                .h(50.)
                .px(10.)
                .hover(p.hover)
                .child(icon(
                    if selected { "check" } else { "max" },
                    if selected { p.orange } else { p.muted },
                ))
                .child(
                    col()
                        .grow(1.)
                        .child(label(name, 13., 600., p.ink).truncate())
                        .child(label(url, 12., 400., p.muted).truncate()),
                )
                .on_press(move |s: &mut State| {
                    if !s.skipped.remove(&i) {
                        s.skipped.insert(i);
                    }
                }),
        );
    }
    col()
        .grow(1.)
        .gap(10.)
        .child(
            row()
                .gap(8.)
                .child(field(s, "search", "Filter files", p).grow(1.))
                .child(button("all", "All", false, p).on_press(|s: &mut State| s.skipped.clear()))
                .child(
                    button("none", "None", false, p)
                        .on_press(|s: &mut State| s.skipped = (0..s.batch.len()).collect()),
                ),
        )
        .child(list)
        .child(
            row()
                .center_y()
                .gap(8.)
                .child(label(
                    format!(
                        "{} of {} selected",
                        s.batch.len() - s.skipped.len(),
                        s.batch.len()
                    ),
                    13.,
                    500.,
                    p.muted,
                ))
                .child(flex())
                .child(cancel(p))
                .child(button("queue", "Queue Downloads", true, p).on_press(State::queue)),
        )
}
fn torrent(s: &State, id: &str, p: Palette) -> El {
    let Some(job) = s.jobs.iter().find(|j| j["job_id"] == id) else {
        return label("Transfer ended", 13., 500., p.ink);
    };
    let waiting = job["wait_for_selection"] == true;
    let mut root = col()
        .grow(1.)
        .gap(10.)
        .child(label(val(job, "filename"), 16., 650., p.ink).truncate());
    if waiting {
        root = root.child(
            row()
                .center_y()
                .gap(6.)
                .child(field(s, "torrent_path", "Save to", p).grow(1.))
                .child(browse("torrent_path", p)),
        );
    }
    let mut options = row()
        .center_y()
        .gap(6.)
        .child(label(
            format!(
                "{} / {}",
                bytes(number(job, "selected_size")),
                bytes(number(job, "total_size"))
            ),
            13.,
            550.,
            p.muted,
        ))
        .child(flex());
    for (op, name) in [("select-all", "All"), ("deselect-all", "None")] {
        let path = format!("/torrent/{id}/files/{op}");
        options = options.child(
            button(op, name, false, p).on_press(move |s: &mut State| s.post(&path, json!({}))),
        );
    }
    let mut list = scroll("torrent-files").gap(4.);
    let files = job["files"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if files.is_empty() {
        list = list.child(label("Fetching metadata…", 14., 500., p.muted));
    }
    let mut groups = HashSet::new();
    for file in files {
        let name = val(file, "path");
        if let Some((group, _)) = name.rsplit_once('/')
            && groups.insert(group.to_owned())
        {
            let mut header = row()
                .center_y()
                .gap(8.)
                .child(label(group, 13., 650., p.ink).truncate().grow(1.));
            for (op, title) in [("select-dir", "All"), ("deselect-dir", "None")] {
                let path = format!("/torrent/{id}/files/{op}");
                let dir = group.to_owned();
                header = header.child(
                    button(op, title, false, p)
                        .on_press(move |s: &mut State| s.post(&path, json!({"dir_path":dir}))),
                );
            }
            list = list.child(header.key(format!("dir-{group}")));
        }
        let index = file["index"].to_string();
        let path = format!("/torrent/{id}/files/priorities");
        let priority = file["priority"].as_u64().unwrap_or(4);
        let choose = |value: u64| {
            let key = index.clone();
            let path = path.clone();
            move |s: &mut State| s.post(&path, json!({"priorities":{(key.clone()):value}}))
        };
        list = list.child(
            row()
                .key(format!("item-{index}"))
                .h(38.)
                .center_y()
                .gap(8.)
                .child(
                    click("select", &name)
                        .role("checkbox")
                        .checked(priority > 0)
                        .grow(1.)
                        .hover(p.hover)
                        .child(icon(if priority > 0 { "check" } else { "max" }, p.orange))
                        .child(label(&name, 13., 400., p.ink).truncate_middle().grow(1.))
                        .on_press(choose(if priority > 0 { 0 } else { 4 })),
                )
                .child(label(bytes(number(file, "size")), 12., 400., p.muted))
                .child(
                    button("priority", &format!("Priority {priority}"), false, p)
                        .h(28.)
                        .on_press(choose(priority % 7 + 1)),
                ),
        );
    }
    let job_id = id.to_owned();
    let cancel_id = id.to_owned();
    let mut footer = row().gap(8.).child(flex());
    if waiting {
        footer = footer.child(button("cancel-torrent", "Cancel", false, p).on_press(
            move |s: &mut State| {
                s.post(&format!("/download/{cancel_id}/cancel"), json!({}));
                s.dialog = Dialog::None;
            },
        ));
        if number(job, "selected_size") > 0. {
            footer = footer.child(
                button("start", "Download", true, p)
                    .on_press(move |s: &mut State| s.resume_torrent(job_id.clone())),
            );
        }
    } else {
        footer = footer.child(button("done", "Done", true, p).on_press(close));
    }
    root.child(options).child(list).child(footer)
}
pub(super) fn overlay(s: &State, p: Palette, compact: bool) -> El {
    let (title, body) =
        match &s.dialog {
            Dialog::Welcome | Dialog::Extensions => return welcome(s, p, compact),
            Dialog::Browsers => ("Extensions", browsers(p, false)),
            Dialog::Connections => ("Connections", connections(s, p)),
            Dialog::Batch => ("Batch download", batch(s, p)),
            Dialog::Html => (
                "This link is a webpage",
                col()
                    .gap(12.)
                    .child(button("scan", "Scan for downloads", true, p).on_press(
                        |s: &mut State| s.post("/batch-scan", json!({"url":s.field("url")})),
                    ))
                    .child(button("direct", "Download directly", false, p).on_press(State::start)),
            ),
            Dialog::Torrent(id) => ("Add Torrent", torrent(s, id, p)),
            Dialog::Verify(file) => {
                let file = file.clone();
                (
                    "Verify checksum",
                    col()
                        .gap(12.)
                        .child(field(s, "hash", "MD5, SHA-1 or SHA-256", p))
                        .child(button("verify-now", "Verify", true, p).on_press(
                            move |s: &mut State| {
                                s.post(
                                    "/verify-checksum",
                                    json!({"file_path":file,"expected":s.field("hash")}),
                                )
                            },
                        )),
                )
            }
            Dialog::Limit(ip) => {
                let ip = ip.clone();
                (
                    "Speed limit (MB/s)",
                    col()
                        .gap(12.)
                        .child(label("Enter 0 for unlimited speed.", 13., 400., p.muted))
                        .child(field(s, "limit", "MB/s", p))
                        .child(
                            button("apply", "OK", true, p).on_press(move |s: &mut State| {
                                match s.field("limit").parse::<f64>() {
                                    Ok(n) if n >= 0. && (n * 1048576.).is_finite() => {
                                        s.limits[&ip] = json!(n * 1048576.);
                                        s.dialog = Dialog::Connections;
                                    }
                                    _ => s.notice = "Enter a valid speed.".into(),
                                }
                            }),
                        ),
                )
            }
            Dialog::Confirm(title, target) => {
                let action = title.clone();
                let target = target.clone();
                (
                    title.as_str(),
                    col()
                        .gap(16.)
                        .child(
                            label(
                                if title == "Delete file" {
                                    target.clone()
                                } else {
                                    "Are you sure you want to continue?".into()
                                },
                                13.,
                                400.,
                                p.muted,
                            )
                            .wrap(),
                        )
                        .child(row().gap(8.).child(flex()).child(cancel(p)).child(
                            button("confirm", "Confirm", true, p).on_press(move |s: &mut State| {
                                s.dialog = Dialog::None;
                                match action.as_str() {
                                    "Cancel download" => {
                                        s.post(&format!("/download/{target}/cancel"), json!({}))
                                    }
                                    "Delete file" => {
                                        s.request("DELETE", "/file", json!({"file_path":target}))
                                    }
                                    "Clear History" => s.post("/history/clear", json!({})),
                                    "Reset settings" => s.post("/settings/reset", json!({})),
                                    _ => {}
                                }
                            }),
                        )),
                )
            }
            Dialog::None => return el(),
        };
    let large = matches!(s.dialog, Dialog::Torrent(_) | Dialog::Batch);
    let mut dialog = col()
        .key("modal")
        .role("dialog")
        .label(title.to_owned())
        .w(if large { 680. } else { 430. })
        .max_w_full()
        .max_h_full()
        .padding(22.)
        .radius(16.)
        .border(1., p.line)
        .fill(p.panel)
        .gap(14.)
        .modal_tx(true, close)
        .on_escape(close);
    if large {
        dialog = dialog.h(530.);
    }
    dialog = dialog
        .child(
            row()
                .center_y()
                .child(label(title, 20., 700., p.ink))
                .child(flex())
                .child(tool("back", "Close", "close", p).on_press(close)),
        )
        .child(body);
    if !s.notice.is_empty() {
        dialog = dialog.child(label(&s.notice, 13., 500., p.orange).wrap());
    }
    col()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .padding(18.)
        .center()
        .fill(Color::BLACK.alpha(0.52))
        .child(dialog)
}
