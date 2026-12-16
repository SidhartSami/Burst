// Burst Extension — background.js
// Minimal extension: icon status (orange/gray).
// Intercepts ONLY magnet links and .torrent files.
// All other files (PDFs, documents, media, executables, web pages, etc.) download normally in browser.
// No popup, no settings, no dropdown.

const SETUP_URL = "https://sidhartsami.github.io/getburst/welcome";
const NATIVE_HOST = "com.burst.download.manager";
const API_BASE = "http://127.0.0.1:59284";

const actionApi = chrome.action || (typeof browser !== "undefined" && browser.action);

// ── Status & Icon Management ──────────────────────────────────────────────────

let isBurstOnline = false;

function setIconStatus(online) {
  isBurstOnline = online;
  const suffix = online ? "_orange.png" : "_gray.png";
  const iconPaths = {
    16: `icons/icon16${suffix}`,
    32: `icons/icon32${suffix}`,
    48: `icons/icon48${suffix}`,
    128: `icons/icon128${suffix}`,
  };

  if (actionApi && actionApi.setIcon) {
    actionApi.setIcon({ path: iconPaths });
  }
  if (actionApi && actionApi.setTitle) {
    actionApi.setTitle({
      title: online
        ? "Burst is running"
        : "Burst is offline. Click to install or open the desktop app.",
    });
  }
}

async function checkBurstStatus() {
  try {
    const controller = new AbortController();
    const timeoutId = setTimeout(() => controller.abort(), 1200);
    const res = await fetch(`${API_BASE}/settings`, {
      method: "GET",
      signal: controller.signal,
    });
    clearTimeout(timeoutId);
    if (res.ok) {
      setIconStatus(true);
      return true;
    }
  } catch (err) {
    // Backend not responding
  }
  setIconStatus(false);
  return false;
}

// Check status on startup and install
chrome.runtime.onStartup.addListener(() => checkBurstStatus());

chrome.runtime.onInstalled.addListener((details) => {
  if (details.reason === "install") {
    chrome.tabs.create({ url: SETUP_URL });
  }
  checkBurstStatus();
  setupContextMenu();
});

// Periodic alarm to keep status fresh
chrome.alarms.create("burst-status-check", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === "burst-status-check") checkBurstStatus();
});

setInterval(checkBurstStatus, 10000);
checkBurstStatus();

// ── Toolbar Icon Click ────────────────────────────────────────────────────────
// No popup or dropdown: clicking icon brings Burst window to front if running
if (actionApi && actionApi.onClicked) {
  actionApi.onClicked.addListener(async () => {
    const online = await checkBurstStatus();
    if (online) {
      try {
        await fetch(`${API_BASE}/show`, { method: "POST" });
      } catch (e) {}
    } else {
      chrome.tabs.create({ url: SETUP_URL });
    }
  });
}

// ── Native Messaging ──────────────────────────────────────────────────────────

function sendToBurst(url) {
  return new Promise((resolve, reject) => {
    chrome.runtime.sendNativeMessage(
      NATIVE_HOST,
      { url },
      (response) => {
        if (chrome.runtime.lastError) {
          reject(chrome.runtime.lastError.message);
        } else {
          resolve(response);
        }
      }
    );
  });
}

// ── Download Interception (Torrent & Magnet ONLY) ─────────────────────────────
// We ONLY intercept magnet links and .torrent files.
// PDFs and other files are NEVER interrupted — browser handles them as normal.

function isTorrentOrMagnet(downloadItem) {
  const rawUrl = downloadItem.finalUrl || downloadItem.url || "";
  const urlLower = rawUrl.toLowerCase().trim();

  // Magnet link
  if (urlLower.startsWith("magnet:")) return true;

  // URL ends with .torrent (ignoring query/hash)
  try {
    const parsed = new URL(rawUrl);
    if (parsed.pathname.toLowerCase().endsWith(".torrent")) {
      return true;
    }
  } catch (e) {
    if (urlLower.split(/[?#]/)[0].endsWith(".torrent")) {
      return true;
    }
  }

  // Filename suggested by browser ends with .torrent
  if (downloadItem.filename && downloadItem.filename.toLowerCase().endsWith(".torrent")) {
    return true;
  }

  // MIME type is torrent
  if (downloadItem.mime && downloadItem.mime.toLowerCase() === "application/x-bittorrent") {
    return true;
  }

  return false;
}

chrome.downloads.onDeterminingFilename.addListener((downloadItem, suggest) => {
  if (!isBurstOnline || !isTorrentOrMagnet(downloadItem)) {
    // NOT a torrent/magnet or Burst is offline — allow browser to download normally
    suggest();
    return;
  }

  // Cancel the browser download and send to Burst instead
  chrome.downloads.cancel(downloadItem.id, () => {
    chrome.downloads.erase({ id: downloadItem.id });
  });

  const url = downloadItem.finalUrl || downloadItem.url;
  sendToBurst(url)
    .then((result) => {
      if (result && result.success) {
        setIconStatus(true);
        const name = downloadItem.filename || url.split("/").pop()?.split("?")[0] || "torrent";
        notify("Torrent queued in Burst", name);
      } else {
        notify("Burst Error", result?.error || "Unknown error", true);
      }
    })
    .catch((err) => {
      setIconStatus(false);
      notify("Burst Error", `Could not reach Burst: ${err}`, true);
    });
});

// ── Context Menu — right-click any link ──────────────────────────────────────

function setupContextMenu() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "burst-download",
      title: "Download with Burst",
      contexts: ["link"],
    });
  });
}

chrome.contextMenus.onClicked.addListener(async (info) => {
  const url = info.linkUrl || info.srcUrl;
  if (!url) return;

  try {
    const result = await sendToBurst(url);
    if (result && result.success) {
      setIconStatus(true);
      const isTorrent = url.startsWith("magnet:") || url.includes(".torrent");
      const label = isTorrent ? "Torrent queued in Burst" : "Download started in Burst";
      const detail = isTorrent
        ? "Magnet link sent"
        : (url.split("/").pop()?.split("?")[0] || url);
      notify(label, detail);
    } else {
      notify("Burst Error", result?.error || "Unknown error", true);
    }
  } catch (err) {
    setIconStatus(false);
    notify("Burst Error", `Could not reach Burst: ${err}`, true);
  }
});

// ── Notifications ─────────────────────────────────────────────────────────────

function notify(title, message, isError = false) {
  chrome.notifications.create({
    type: "basic",
    iconUrl: isError ? "icons/icon48_gray.png" : "icons/icon48_orange.png",
    title,
    message: message.length > 80 ? message.slice(0, 80) + "…" : message,
    priority: isError ? 2 : 0,
  });
}

// ── Messages from content scripts (magnet links) ─────────────────────────────

chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (msg.type === "SEND_URL") {
    sendToBurst(msg.url)
      .then((result) => {
        setIconStatus(true);
        sendResponse(result);
      })
      .catch((err) => {
        sendResponse({ success: false, error: err });
      });
    return true;
  }

  if (msg.type === "CHECK_STATUS") {
    checkBurstStatus().then((alive) => sendResponse({ alive }));
    return true;
  }
});
