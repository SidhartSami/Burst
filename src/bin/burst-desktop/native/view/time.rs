//! Display a twelve-hour clock, retaining the scheduler's 24-hour wire format.
use super::*;
use chrono::{NaiveTime, Timelike};
use rune::{Key, KeyEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::native) enum Part {
    Hour,
    Minute,
    Period,
}
use Part::*;
impl Part {
    fn key(self) -> &'static str {
        match self {
            Hour => "hour",
            Minute => "minute",
            Period => "period",
        }
    }
    fn count(self) -> u32 {
        match self {
            Hour => 12,
            Minute => 60,
            Period => 2,
        }
    }
    fn index(self, t: NaiveTime) -> u32 {
        match self {
            Hour => t.hour12().1 - 1,
            Minute => t.minute(),
            Period => t.hour() / 12,
        }
    }
    fn title(self, index: u32) -> String {
        match self {
            Hour => format!("{:02}", index + 1),
            Minute => format!("{index:02}"),
            Period => {
                if index == 0 {
                    "AM".into()
                } else {
                    "PM".into()
                }
            }
        }
    }
    fn set(self, s: &mut State, index: u32) {
        let t = current(s);
        let (hour, min) = match self {
            Hour => ((index + 1) % 12 + 12 * (t.hour() / 12), t.minute()),
            Minute => (t.hour(), index),
            Period => (t.hour() % 12 + index * 12, t.minute()),
        };
        s.set("time", &format!("{hour:02}:{min:02}"));
    }
}
fn current(s: &State) -> NaiveTime {
    NaiveTime::parse_from_str(&s.field("time"), "%H:%M").unwrap_or_default()
}
fn key(s: &mut State, part: Part, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let n = part.count();
    let i = part.index(current(s));
    let next = match part {
        Hour => Minute,
        Minute => Period,
        Period => Hour,
    };
    let prev = match part {
        Hour => Period,
        Minute => Hour,
        Period => Minute,
    };
    let mut advance = false;
    let mut pending = None;
    match &ev.key {
        Key::Up => part.set(s, (i + 1) % n),
        Key::Down => part.set(s, (i + n - 1) % n),
        Key::Right => tx.focus(next.key(), true),
        Key::Left => tx.focus(prev.key(), true),
        Key::Enter => {
            s.menu = None;
            s.pinned = false;
        }
        Key::Text(t)
            if part == Period
                && matches!(t.to_ascii_lowercase().as_str(), "a" | "p" | "am" | "pm") =>
        {
            part.set(s, u32::from(t.to_ascii_lowercase().starts_with('p')))
        }
        Key::Text(t) if part != Period => {
            let Ok(mut v) = t.parse::<u32>() else {
                return false;
            };
            if v > 99 {
                return false;
            }
            let first = s.time_digit.filter(|(k, _)| *k == part);
            if let Some((_, d)) = first
                && t.len() == 1
            {
                v += 10 * d;
            }
            let can_extend =
                first.is_none() && t.len() == 1 && v <= if part == Hour { 1 } else { 5 };
            if can_extend {
                pending = Some((part, v))
            }
            if part == Hour && (1..=12).contains(&v) {
                part.set(s, v - 1);
                advance = !can_extend
            }
            if part == Minute && v < 60 {
                part.set(s, v);
                advance = !can_extend
            }
        }
        _ => return false,
    }
    s.time_digit = pending;
    if advance {
        tx.focus(next.key(), true)
    }
    true
}
pub(super) fn field(s: &State, p: Palette) -> El {
    let t = current(s);
    let mut control = row()
        .key("time")
        .h(40.)
        .center_y()
        .fill(p.bg)
        .border(
            1.,
            if s.menu == Some(Menu::Time) {
                p.orange
            } else {
                p.line
            },
        )
        .radius(9.)
        .px(12.);
    for part in [Hour, Minute, Period] {
        if part == Minute {
            control = control.child(label(":", 13., 450., p.ink))
        }
        if part == Period {
            control = control.child(el().w(4.))
        }
        let text = part.title(part.index(t));
        control = control.child(
            click(part.key(), &format!("{} {text}", part.key()))
                .role("spinbutton")
                .h(24.)
                .radius(3.)
                .hover(p.hover)
                .child(label(text, 13., 450., p.ink))
                .on_focus_change(move |s: &mut State, _, _| s.time_digit = None)
                .on_key(move |s: &mut State, e, tx| key(s, part, e, tx)),
        );
    }
    control.child(flex()).child(
        click("pick-time", "Show time picker")
            .size(18., 26.)
            .child(icon("clock", p.ink).size(14., 14.))
            .on_press(|s: &mut State, tx: &mut Tx| {
                s.menu = if s.menu == Some(Menu::Time) {
                    None
                } else {
                    Some(Menu::Time)
                };
                s.pinned = s.menu.is_some();
                if s.pinned {
                    for part in [Hour, Minute] {
                        tx.scroll_to_y(
                            format!("{}-list", part.key()),
                            (part.index(current(s)) as f32 - 2.).max(0.) * 30.,
                        );
                    }
                }
            }),
    )
}
pub(super) fn popup(s: &State, p: Palette) -> El {
    let t = current(s);
    let mut panel = row().w(184.).h(192.).padding(6.).gap(4.);
    for part in [Hour, Minute, Period] {
        let mut list = col()
            .key(format!("{}-list", part.key()))
            .grow(1.)
            .scroll(ScrollSpec::default());
        for index in 0..part.count() {
            let selected = part.index(t) == index;
            let title = part.title(index);
            list = list.child(
                click(&format!("{}-{title}", part.key()), &title)
                    .h(30.)
                    .radius(4.)
                    .role("option")
                    .checked(selected)
                    .fill(if selected {
                        Color::srgb(0x1967d2)
                    } else {
                        p.panel
                    })
                    .hover(if selected {
                        Color::srgb(0x1967d2)
                    } else {
                        p.hover
                    })
                    .child(label(
                        title,
                        14.,
                        500.,
                        if selected { Color::WHITE } else { p.ink },
                    ))
                    .on_press(move |s: &mut State| part.set(s, index))
                    .on_key(move |s: &mut State, e, tx| key(s, part, e, tx)),
            );
        }
        panel = panel.child(list);
    }
    panel
}
