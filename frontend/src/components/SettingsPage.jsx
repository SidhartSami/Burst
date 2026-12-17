import { useState } from "react";
import { ChevronDown, FolderOpen, RotateCcw } from "lucide-react";

const sections = [
  {
    title: "Chunking",
    fields: [
      { key: "BASE_CHUNK_SIZE", label: "Chunk size", unit: "MB", scale: 1048576, step: 1,
        help: "Larger chunks reduce the number of requests on fast connections." },
      { key: "MIN_CHUNK_SIZE", label: "Minimum chunk", unit: "KB", scale: 1024, step: 64,
        help: "Smallest chunk Burst can assign to a slower connection." },
      { key: "MAX_CHUNK_SIZE", label: "Maximum chunk", unit: "MB", scale: 1048576, step: 1,
        help: "Limits how much data one connection handles at a time." },
    ],
  },
  {
    title: "Rebalancing",
    fields: [
      { key: "WEIGHT_REBALANCE_INTERVAL_SECONDS", label: "Rebalance interval", unit: "sec", step: 1,
        help: "How often Burst adjusts the workload based on connection speeds." },
      { key: "MIN_INTERFACE_SPEED_THRESHOLD", label: "Minimum speed", unit: "KB/s", scale: 1 / 1024, step: 10,
        help: "A connection below this speed pauses after the grace period." },
      { key: "SLOW_INTERFACE_GRACE_PERIOD", label: "Grace period", unit: "sec", step: 1,
        help: "How long to wait before moving work to faster connections." },
    ],
  },
  {
    title: "Network recovery",
    fields: [
      { key: "SINGLE_INTERFACE_RECONNECT_TIMEOUT", label: "Reconnect timeout", unit: "sec", step: 30,
        help: "How long to wait after losing the connection. Set to 0 to keep trying." },
    ],
  },
];

function SettingRow({ id, label, description, children }) {
  return (
    <div className="setting-row">
      <div className="setting-name">
        <label htmlFor={id}>{label}</label>
        {description && <p id={id + "-help"}>{description}</p>}
      </div>
      {children}
    </div>
  );
}

export default function SettingsPage({ api, settings, setSettings, theme, setTheme, browse, notify }) {
  const [changes, setChanges] = useState({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const dirty = Object.keys(changes).length > 0;

  function edit(key, value) {
    setError("");
    setChanges(previous => {
      const next = { ...previous, [key]: value };
      if (value === settings[key]) delete next[key];
      return next;
    });
  }

  async function update(action, patch = {}) {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const clipboard = action === "clipboard";
      let suffix = "";
      if (clipboard) suffix = "/clipboard-monitor?enabled=" + patch.CLIPBOARD_MONITOR_ENABLED;
      if (action === "reset") suffix = "/reset";
      const response = await fetch(api + "/settings" + suffix, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: suffix ? undefined : JSON.stringify({ settings: patch }),
      });
      const data = await response.json();
      if (!response.ok) throw new Error(data.detail || "Could not save settings.");
      if (clipboard && !data.supported) {
        throw new Error(data.reason === "pywin32_not_installed"
          ? "Install pywin32 and restart Burst to use the clipboard monitor."
          : "Clipboard monitoring is unavailable on this system.");
      }
      const saved = data.settings || { ...settings, ...patch };
      setSettings(saved);
      setTheme(saved.THEME_MODE);
      if (action === "reset" || action === "save") {
        setChanges({});
        notify(action === "reset" ? "Default settings restored." : "Settings saved.");
      }
    } catch (err) {
      setError(err.message || "Could not save settings.");
    } finally {
      setBusy(false);
    }
  }

  if (!settings) return <div className="content-body" role="status">Loading settings…</div>;
  const startOnBoot = changes.START_ON_BOOT ?? settings.START_ON_BOOT;
  const downloadPath = changes.DOWNLOAD_PATH ?? settings.DOWNLOAD_PATH;

  return (
    <form className="settings-page desktop-page" noValidate onSubmit={event => {
      event.preventDefault();
      if (!downloadPath.trim()) return setError("Choose a default download folder.");
      if (Object.values(changes).some(value => value === "" || (typeof value === "number" && value < 0))) {
        return setError("Enter a nonnegative number for each setting.");
      }
      if (dirty) update("save", changes);
    }}>
      <header className="desktop-page-header">
        <h1>Settings</h1>
        <div className="settings-actions">
          <button className="reset-settings" type="button" disabled={busy} onClick={() => update("reset")}>
            <RotateCcw size={14} /> Reset defaults
          </button>
          <button type="submit" className="btn-primary" disabled={busy || !dirty}>Save changes</button>
        </div>
        {error && <p role="alert">{error}</p>}
      </header>

      <fieldset className="settings-grid" disabled={busy}>
        <section>
          <h2>General</h2>
          <div className="preferences">
            <SettingRow id="default-folder" label="Default download folder">
              <div className="desktop-control folder-setting">
                <input id="default-folder" type="text" required value={downloadPath}
                  onChange={event => edit("DOWNLOAD_PATH", event.target.value)} />
                <button type="button" title="Browse folders" aria-label="Browse folders"
                  onClick={() => browse(folder => edit("DOWNLOAD_PATH", folder))}>
                  <FolderOpen size={17} />
                </button>
              </div>
            </SettingRow>
            <SettingRow id="theme-mode" label="Appearance">
              <div className="desktop-control theme-setting">
                <select id="theme-mode" value={theme}
                  onChange={event => update("theme", { THEME_MODE: event.target.value })}>
                  <option value="system">System default</option>
                  <option value="light">Light</option>
                  <option value="dark">Dark</option>
                </select>
                <ChevronDown size={15} />
              </div>
            </SettingRow>
            <SettingRow id="start-on-boot" label="Launch at startup"
              description="Start Burst in the background when you sign in.">
              <input id="start-on-boot" className="preference-switch" type="checkbox" role="switch"
                aria-describedby="start-on-boot-help" checked={startOnBoot}
                onChange={event => edit("START_ON_BOOT", event.target.checked)} />
            </SettingRow>
            <SettingRow id="clipboard-monitor" label="Clipboard monitor"
              description="Detect download links copied to the clipboard.">
              <input id="clipboard-monitor" className="preference-switch" type="checkbox" role="switch"
                aria-describedby="clipboard-monitor-help" checked={settings.CLIPBOARD_MONITOR_ENABLED}
                onChange={event => update("clipboard", { CLIPBOARD_MONITOR_ENABLED: event.target.checked })} />
            </SettingRow>
          </div>
        </section>

        <section>
          <h2>Advanced</h2>
          <div className="preferences">
            {sections.map(section => (
              <details key={section.title} className="settings-group">
                <summary>
                  {section.title}
                  {section.fields.some(({ key }) => key in changes) && <span>Unsaved</span>}
                  <ChevronDown size={16} aria-hidden="true" />
                </summary>
                <div>
                  {section.fields.map(({ key, label, help, unit, scale = 1, step }) => {
                    const value = changes[key] ?? settings[key];
                    const display = value === "" ? "" : Math.round(value / scale * 100) / 100;
                    return (
                      <SettingRow key={key} id={key} label={label} description={help}>
                        <div className="desktop-control numeric-setting">
                          <input id={key} type="number" required min={0} step={step}
                            aria-describedby={key + "-unit " + key + "-help"} value={display}
                            onChange={event => {
                              const raw = event.target.value;
                              edit(key, raw === "" ? "" : Number(raw) * scale);
                            }} />
                          <span id={key + "-unit"}>{unit}</span>
                        </div>
                      </SettingRow>
                    );
                  })}
                </div>
              </details>
            ))}
          </div>
        </section>
      </fieldset>
      <footer>Burst {__BURST_VERSION__} · Rust</footer>
    </form>
  );
}
