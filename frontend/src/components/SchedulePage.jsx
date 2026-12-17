import { useEffect, useRef, useState } from "react";
import {
  AlertCircle, CalendarClock, CalendarPlus, ChevronDown, ChevronLeft, ChevronRight,
  Clock, FolderOpen, Link2, Repeat, X,
} from "lucide-react";

const pad = number => String(number).padStart(2, "0");
const dateKey = d => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const timeKey = d => `${pad(d.getHours())}:${pad(d.getMinutes())}`;
const localDate = key => new Date(key + "T00:00:00");
const fullDate = new Intl.DateTimeFormat(undefined, { dateStyle: "full" });
const monthTitle = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
const clockTime = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const shortDate = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric", weekday: "short" });
const repeatLabels = { once: "Once", daily: "Daily", weekly: "Weekly" };

function folderPath(path) {
  if (path.endsWith("/") || path.endsWith("\\")) return path;
  return path + (path.includes("\\") ? "\\" : "/");
}

function addDays(date, days) {
  const result = new Date(date);
  result.setDate(date.getDate() + days);
  return result;
}

export function newSchedule() {
  const next = new Date();
  next.setMinutes((Math.floor(next.getMinutes() / 30) + 1) * 30, 0, 0);
  return { url: "", path: null, date: dateKey(next), time: timeKey(next), repeat: "once" };
}

function downloadName(link) {
  try {
    const url = new URL(link);
    if (url.protocol === "magnet:") return url.searchParams.get("dn") || "Magnet download";
    return decodeURIComponent(url.pathname.split("/").filter(Boolean).pop() || url.hostname);
  } catch {
    return link || "Download";
  }
}

function dateLabel(date, today) {
  if (dateKey(date) === dateKey(today)) return "Today";
  if (dateKey(date) === dateKey(addDays(today, 1))) return "Tomorrow";
  if (date.getFullYear() !== today.getFullYear()) {
    return date.toLocaleDateString(undefined, { month: "short", day: "numeric", year: "numeric" });
  }
  return shortDate.format(date);
}

function Calendar({ date, today, schedules, onPick }) {
  const [cursor, setCursor] = useState(date || dateKey(today));
  const focusDay = useRef(false);
  const grid = useRef(null);
  const visible = localDate(cursor);
  const year = visible.getFullYear();
  const month = visible.getMonth();
  const first = new Date(year, month, 1);
  const start = addDays(first, -first.getDay());
  const earliest = dateKey(today);
  const booked = new Set(schedules.map(entry => dateKey(new Date(entry.scheduled_time))));

  useEffect(() => {
    if (date) setCursor(date);
  }, [date]);

  useEffect(() => {
    if (focusDay.current) {
      grid.current.querySelector('[tabindex="0"]')?.focus();
      focusDay.current = false;
    }
  }, [cursor]);

  function changeMonth(direction) {
    const next = new Date(year, month + direction, 1);
    const key = date.slice(0, 7) === dateKey(next).slice(0, 7) ? date : dateKey(next);
    setCursor(key < earliest ? earliest : key);
  }

  function move(event, day) {
    const offsets = { ArrowUp: -7, ArrowDown: 7, ArrowLeft: -1, ArrowRight: 1 };
    if (!(event.key in offsets)) return;
    event.preventDefault();
    const next = dateKey(addDays(day, offsets[event.key]));
    if (next < earliest) return;
    focusDay.current = true;
    setCursor(next);
  }

  return (
    <div className="calendar" role="group" aria-label="Start date">
      <div className="calendar-header">
        <h2 aria-live="polite">{monthTitle.format(first)}</h2>
        <button type="button" aria-label="Previous month" disabled={dateKey(first) <= earliest}
          onClick={() => changeMonth(-1)}><ChevronLeft size={17} /></button>
        <button type="button" aria-label="Next month" onClick={() => changeMonth(1)}>
          <ChevronRight size={17} />
        </button>
      </div>
      <div className="calendar-grid" ref={grid}>
        {["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"].map(label =>
          <span key={label} aria-hidden="true">{label}</span>
        )}
        {Array.from({ length: 42 }, (_, index) => {
          const day = addDays(start, index);
          const key = dateKey(day);
          const hasDownload = booked.has(key);
          return (
            <button key={key} type="button" disabled={key < earliest}
              className={day.getMonth() === month ? "" : "adjacent-month"}
              aria-label={fullDate.format(day) + (hasDownload ? ", download scheduled" : "")}
              aria-pressed={key === date} aria-current={key === earliest ? "date" : undefined}
              tabIndex={key === cursor ? 0 : -1}
              onKeyDown={event => move(event, day)}
              onClick={() => { setCursor(key); onPick(key); }}>
              {day.getDate()}
              {hasDownload && <i aria-hidden="true" />}
            </button>
          );
        })}
      </div>
      <div className="calendar-shortcuts">
        <button type="button" onClick={() => { setCursor(earliest); onPick(earliest); }}>Today</button>
        <button type="button" onClick={() => {
          const tomorrow = dateKey(addDays(today, 1));
          setCursor(tomorrow);
          onPick(tomorrow);
        }}>Tomorrow</button>
      </div>
    </div>
  );
}

function Agenda({ entries, today, missed = false, onCancel, onReschedule, onDismiss }) {
  return (
    <section className="agenda">
      <div className="agenda-heading">
        <h2>{missed ? "Missed" : "Upcoming"}</h2>
        {entries.length > 0 && <span>{entries.length}</span>}
        {missed && <button type="button" onClick={onDismiss}>Dismiss all</button>}
      </div>
      {!entries.length ? (
        <div className="agenda-empty"><CalendarClock size={22} /> No upcoming downloads</div>
      ) : (
        <ul>
          {entries.map(entry => {
            const start = new Date(entry.scheduled_time);
            const name = downloadName(entry.url);
            return (
              <li key={entry.schedule_id}>
                <div className="agenda-date" aria-hidden="true">
                  <span>{start.toLocaleDateString(undefined, { month: "short" })}</span>
                  <strong>{start.getDate()}</strong>
                </div>
                <div className="agenda-item">
                  <strong title={name}>{name}</strong>
                  <time dateTime={entry.scheduled_time}>{dateLabel(start, today)} · {clockTime.format(start)}</time>
                </div>
                {entry.repeat && entry.repeat !== "once" && (
                  <span className="agenda-repeat"><Repeat size={13} />{repeatLabels[entry.repeat]}</span>
                )}
                {missed ? (
                  <button type="button" onClick={() => onReschedule(entry)}>Reschedule</button>
                ) : (
                  <button className="agenda-cancel" type="button" onClick={() => onCancel(entry.schedule_id)}
                    aria-label={`Cancel ${name}`} title="Cancel schedule"><X size={16} /></button>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

export default function SchedulePage({
  api, draft, setDraft, defaultPath, browse, schedules, setSchedules, missed, setMissed, notify,
}) {
  const [now, setNow] = useState(() => new Date());
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const linkField = useRef(null);
  const path = draft.path ?? folderPath(defaultPath);
  const scheduledTime = `${draft.date}T${draft.time}:00`;
  const start = new Date(scheduledTime);
  const validTime = Number.isFinite(start.getTime()) && timeKey(start) === draft.time;

  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), 15000);
    return () => clearInterval(timer);
  }, []);

  function change(fields) {
    setDraft(previous => ({ ...previous, ...fields }));
    setError("");
  }

  async function submit(event) {
    event.preventDefault();
    if (saving) return;
    if (!draft.url.trim()) {
      linkField.current.focus();
      return setError("Enter a download link.");
    }
    if (!path.trim()) return setError("Choose where to save the download.");
    if (!validTime || start <= new Date()) return setError("Choose a future date and time.");
    setSaving(true);
    try {
      const response = await fetch(api + "/schedule", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          url: draft.url.trim(), output_path: path.trim(), scheduled_time: scheduledTime, repeat: draft.repeat,
        }),
      });
      const entry = await response.json();
      if (!response.ok) return setError(entry.detail || "Could not schedule the download.");
      setSchedules(previous => [...previous, entry].sort((a, b) =>
        new Date(a.scheduled_time) - new Date(b.scheduled_time)
      ));
      setDraft({ ...newSchedule(), path: draft.path });
      notify("Download scheduled.");
    } catch {
      setError("Could not connect to Burst. Try again.");
    } finally {
      setSaving(false);
    }
  }

  async function remove(id) {
    try {
      const response = await fetch(api + "/schedules/" + id, { method: "DELETE" });
      if (!response.ok) throw new Error();
      if (id === "missed") setMissed([]);
      else setSchedules(previous => previous.filter(entry => entry.schedule_id !== id));
    } catch {
      notify(id === "missed" ? "Could not dismiss missed downloads." : "Could not cancel the schedule.");
    }
  }

  function reschedule(entry) {
    const previous = new Date(entry.scheduled_time);
    change({
      url: entry.url, path: entry.output_path, repeat: entry.repeat || "once",
      date: dateKey(addDays(new Date(), 1)), time: timeKey(previous),
    });
    linkField.current.focus();
  }

  return (
    <div className="schedule-page desktop-page">
      <header className="desktop-page-header">
        <h1>Schedule</h1>
        <span className="local-time"><Clock size={15} /> Local time · {clockTime.format(now)}</span>
      </header>
      <form onSubmit={submit} noValidate>
        <fieldset className="schedule-composer" disabled={saving}>
          <Calendar date={draft.date} today={now} schedules={schedules} onPick={date => change({ date })} />
          <div className="schedule-details">
            <label className="schedule-field">
              Download link
              <span className="desktop-control">
                <Link2 size={16} />
                <input ref={linkField} id="schedule-url-input" type="text" autoComplete="off"
                  placeholder="Paste a file URL or magnet link" value={draft.url}
                  onChange={event => change({ url: event.target.value })} />
              </span>
            </label>
            <div className="schedule-field">
              <label htmlFor="schedule-path-input">Save to</label>
              <div className="desktop-control">
                <input id="schedule-path-input" type="text" placeholder="Choose a folder"
                  value={path} onChange={event => change({ path: event.target.value })} />
                <button type="button" title="Browse folders" aria-label="Browse folders"
                  onClick={() => browse(folder => change({ path: folderPath(folder) }))}>
                  <FolderOpen size={17} />
                </button>
              </div>
            </div>
            <div className="schedule-options">
              <label className="schedule-field compact-date">
                Start date
                <span className="desktop-control">
                  <input type="date" min={dateKey(now)} value={draft.date}
                    onChange={event => change({ date: event.target.value })} />
                </span>
              </label>
              <label className="schedule-field">
                Start time
                <span className="desktop-control">
                  <input type="time" value={draft.time} onChange={event => change({ time: event.target.value })} />
                </span>
              </label>
              <label className="schedule-field">
                Repeat
                <span className="desktop-control">
                  <select value={draft.repeat} onChange={event => change({ repeat: event.target.value })}>
                    {Object.entries(repeatLabels).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
                  </select>
                  <ChevronDown size={15} />
                </span>
              </label>
            </div>
            <div className="schedule-footer">
              <span aria-live="polite">
                {validTime && <>{dateLabel(start, now)} · {clockTime.format(start)}</>}
              </span>
              <button type="submit" className="btn-primary" id="schedule-submit-btn">
                <CalendarPlus size={16} />{saving ? "Scheduling…" : "Schedule download"}
              </button>
            </div>
            {error && <div className="schedule-error" role="alert"><AlertCircle size={15} />{error}</div>}
          </div>
        </fieldset>
      </form>
      {missed.length > 0 && <Agenda entries={missed} today={now} missed
        onReschedule={reschedule} onDismiss={() => remove("missed")} />}
      <Agenda entries={schedules} today={now} onCancel={remove} />
    </div>
  );
}
