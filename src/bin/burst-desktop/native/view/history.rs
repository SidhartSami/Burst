use super::*;
use chrono::Local;

fn size(job: &Value) -> f64 {
    number(job, "total_downloaded").max(number(job, "size"))
}
fn filename(job: &Value) -> String {
    job["filename"]
        .as_str()
        .or_else(|| {
            job["output_path"]
                .as_str()?
                .rsplit(['/', char::from(92)])
                .next()
        })
        .unwrap_or("Unknown")
        .to_string()
}
fn status(j: &Value) -> El {
    if j["status"] == "failed" {
        icon("error", Color::srgb(0xf87171))
    } else {
        icon("success", Color::srgb(0x4ade80))
    }
}
pub(super) fn recent(s: &State, p: Palette) -> El {
    let mut list = col().gap(8.).mt(12.).child(
        row()
            .gap(10.)
            .center_y()
            .child(label("RECENTLY COMPLETED", 12., 700., p.ink))
            .child(line(p).grow(1.)),
    );
    for j in s.history.iter().take(3) {
        list = list.child(
            row()
                .gap(12.)
                .h(40.)
                .center_y()
                .px(12.)
                .fill(p.panel)
                .radius(10.)
                .border(1., p.line)
                .child(status(j))
                .child(label(filename(j), 13., 550., p.ink).grow(1.).truncate())
                .child(
                    label(bytes(size(j)), 11., 400., p.muted)
                        .px(6.)
                        .py(2.)
                        .border(1., p.line)
                        .radius(4.),
                ),
        );
    }
    list
}
fn verification(s: &State, p: Palette, id: &str, file: &str, url: &str) -> El {
    let path = file.to_owned();
    let busy = s.pending.contains("/verify-checksum");
    let mut form = col()
        .padding(16.)
        .gap(12.)
        .fill(p.raised)
        .radius(10.)
        .child(
            row()
                .gap(10.)
                .center_y()
                .child(
                    field(s, "hash", "Paste MD5, SHA1, or SHA256 hash", p)
                        .fill(p.bg)
                        .grow(1.),
                )
                .child(
                    button(
                        "verify-now",
                        if busy { "Verifying…" } else { "Verify" },
                        false,
                        p,
                    )
                    .on_press(move |s: &mut State| {
                        let hash = s.field("hash");
                        if !hash.is_empty() && !s.pending.contains("/verify-checksum") {
                            s.verification = None;
                            s.post(
                                "/verify-checksum",
                                json!({"file_path":path,"expected":hash}),
                            )
                        }
                    }),
                ),
        );
    let Some((job, hash, v)) = &s.verification else {
        return form;
    };
    if job != id || hash != &s.field("hash") {
        return form;
    }
    let red = Color::srgb(0xf87171);
    if let Some(err) = v["error"].as_str() {
        return form.child(label(err, 13., 500., red).wrap());
    }
    if v["match"] == true {
        return form.child(label(
            format!(
                "Hash matches — file is intact ({})",
                val(v, "algorithm").to_uppercase()
            ),
            13.,
            500.,
            Color::srgb(0x4ade80),
        ));
    }
    let url = url.to_string();
    let file = file.to_string();
    let mut actions = row().gap(10.);
    if !url.is_empty() {
        actions = actions.child(button("again", "Re-download", false, p).on_press(
            move |s: &mut State| {
                s.navigate(Page::Active);
                s.set("url", &url);
                s.submit();
            },
        ));
    }
    form = form
        .child(label(
            "Hash mismatch — file may be corrupted",
            13.,
            500.,
            red,
        ))
        .child(
            label(
                format!("Actual hash: {}", val(v, "actual")),
                11.,
                400.,
                p.muted,
            )
            .wrap()
            .fill(p.bg)
            .padding(8.)
            .radius(4.),
        );
    form.child(
        actions.child(
            button("delete", "Delete file", false, p)
                .border(1., red.alpha(0.3))
                .on_press(move |s: &mut State| {
                    s.dialog = Dialog::Confirm("Delete file".into(), file.clone())
                }),
        ),
    )
}
pub(super) fn page(s: &State, p: Palette) -> El {
    let mut header = row()
        .center_y()
        .h(84.)
        .child(heading("History", p))
        .child(flex());
    if !s.history.is_empty() {
        header = header.child(button("clear", "Clear History", false, p).on_press(
            |s: &mut State| s.dialog = Dialog::Confirm("Clear History".into(), String::new()),
        ))
    }
    let mut list = scroll("history").px(36.).pb(36.).child(header);
    if s.history.is_empty() {
        return list.child(
            label("No completed downloads yet.", 13., 400., p.muted)
                .mt(40.)
                .self_center(),
        );
    }
    let mut previous = String::new();
    for (index, j) in s.history.iter().enumerate() {
        let id = j["job_id"]
            .as_str()
            .or(j["id"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| format!("record-{index}"));
        let (day, time) = if let Some(t) = j["finished_at"]
            .as_f64()
            .and_then(|n| chrono::DateTime::from_timestamp(n as i64, 0))
        {
            let local = t.with_timezone(&Local);
            (
                local.format("%-m/%-d/%Y").to_string(),
                local.format("%-I:%M:%S %p").to_string(),
            )
        } else {
            let stamp = val(j, "timestamp");
            let (d, t) = stamp.split_once(',').unwrap_or(("Unknown Date", ""));
            (d.to_owned(), t.trim().into())
        };
        if previous != day {
            previous = day;
            list = list.child(
                row()
                    .center_y()
                    .gap(8.)
                    .mb(12.)
                    .child(label(previous.to_uppercase(), 11., 750., p.muted))
                    .child(line(p).grow(1.)),
            );
        }
        let path = j["output_path"]
            .as_str()
            .or(j["path"].as_str())
            .unwrap_or("Unknown path");
        let failed = j["status"] == "failed";
        let tag = |name: String| {
            label(name, 10., 650., p.muted)
                .px(8.)
                .py(3.)
                .fill(p.hover)
                .radius(4.)
        };
        let mut tags = row().gap(8.).child(tag(time)).child(tag(bytes(size(j))));
        if !failed {
            let elapsed = number(j, "finished_at") - number(j, "started_at");
            let avg = if elapsed > 0. {
                size(j) / elapsed
            } else {
                number(j, "avgSpeed").max(number(j, "speed_combined"))
            };
            tags = tags.child(tag(format!("{} /S AVG", bytes(avg))));
        }
        let mut entry = row()
            .key(id.clone())
            .padding(16.)
            .gap(16.)
            .radius(10.)
            .border(1., p.line)
            .fill(p.panel)
            .child(status(j))
            .child(
                col()
                    .grow(1.)
                    .child(
                        label(
                            filename(j),
                            15.,
                            600.,
                            if failed { Color::srgb(0xf87171) } else { p.ink },
                        )
                        .truncate()
                        .mb(4.),
                    )
                    .child(label(path, 11., 400., p.muted).truncate().mb(8.))
                    .child(tags),
            );
        let open = s.verify.as_deref() == Some(&id);
        if number(j, "time_saved") > 0. {
            entry = entry.child(label(
                format!("Saved {:.0}s", number(j, "time_saved")),
                12.,
                550.,
                p.orange,
            ))
        }
        if !failed {
            let key = id.clone();
            entry = entry.child(
                tool("verify", "Verify Checksum", "shield", p)
                    .self_center()
                    .on_press(move |s: &mut State| {
                        s.set("hash", "");
                        s.verify = (!open).then(|| key.clone());
                        s.verification = None;
                    }),
            );
        }
        let mut group = col().mb(12.).child(entry);
        if open {
            group = group.child(verification(s, p, &id, path, jobs::source(j)))
        }
        list = list.child(group);
    }
    list
}
