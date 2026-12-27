// FDMX extension popup.
const $ = (id) => document.getElementById(id);
const statusEl = $("status");
const urlInput = $("url");
const mediaList = $("media");
const detect = $("detect");
const diagnostics = $("diagnostics");

function sendToBackground(message) {
  return new Promise((resolve) => {
    try {
      chrome.runtime.sendMessage(message, (response) => {
        void chrome.runtime.lastError;
        resolve(response || { ok: false });
      });
    } catch (e) {
      resolve({ ok: false, error: String(e) });
    }
  });
}

function setStatus(running) {
  statusEl.textContent = running ? "FDMX running" : "App closed";
  statusEl.className = `pill ${running ? "on" : "off"}`;
  statusEl.title = running ? "The FDMX desktop app is connected" : "Start FDMX to use the browser bridge";
}

function fileName(url) {
  try {
    const u = new URL(url);
    const parts = u.pathname.split("/").filter(Boolean);
    return decodeURIComponent(parts[parts.length - 1] || u.hostname);
  } catch {
    return url;
  }
}

function renderMedia(items) {
  mediaList.innerHTML = "";
  if (!items.length) {
    const p = document.createElement("p");
    p.className = "muted";
    p.textContent = "No media found on this page yet. Start playing the video, then scan again.";
    mediaList.appendChild(p);
    return;
  }
  for (const item of items) {
    const row = document.createElement("div");
    row.className = "media-item";
    row.title = item.url;
    const kind = document.createElement("span");
    kind.className = "kind";
    kind.textContent = (item.kind || "media").toUpperCase();
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = item.title || fileName(item.url);
    const send = document.createElement("button");
    send.className = "btn tiny";
    send.textContent = "Send";
    send.addEventListener("click", async (e) => {
      e.stopPropagation();
      send.disabled = true;
      const response = await sendToBackground({
        type: "fdmx:download",
        url: item.url,
        referer: item.pageUrl,
        title: item.title,
        kind: item.kind,
        mime: item.mime,
      });
      send.textContent = response?.ok ? "Sent" : "Failed";
      setTimeout(() => {
        send.disabled = false;
        send.textContent = "Send";
      }, 1600);
    });
    row.append(kind, name, send);
    mediaList.appendChild(row);
  }
}

async function activeTab() {
  return new Promise((resolve) => {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => resolve(tabs[0]));
  });
}

async function refreshStatus() {
  const status = await sendToBackground({ type: "fdmx:status" });
  setStatus(Boolean(status?.ok));
}

async function scan() {
  const tab = await activeTab();
  if (!tab?.id) return;
  mediaList.innerHTML = '<p class="muted">Scanning…</p>';
  try {
    const response = await chrome.tabs.sendMessage(tab.id, { type: "fdmx:collect" });
    renderMedia(response?.media || []);
  } catch {
    renderMedia([]);
  }
}

document.addEventListener("DOMContentLoaded", async () => {
  const tab = await activeTab();
  if (tab?.url) urlInput.value = tab.url.startsWith("http") ? tab.url : "";
  refreshStatus();
  setInterval(refreshStatus, 4000);

  const stored = await new Promise((resolve) =>
    chrome.storage.local.get({ mediaDetection: true, fdmxDiagnostics: false }, resolve),
  );
  detect.checked = stored.mediaDetection !== false;
  diagnostics.checked = stored.fdmxDiagnostics === true;
  try {
    chrome.storage.local.remove("takeoverDownloads");
  } catch {
    // ignore
  }

  if (tab?.id) {
    try {
      const response = await chrome.tabs.sendMessage(tab.id, { type: "fdmx:collect" });
      renderMedia((response?.media || []).slice(0, 6));
    } catch {
      renderMedia([]);
    }
  }
});

$("download").addEventListener("click", async () => {
  const url = urlInput.value.trim();
  if (!url) {
    urlInput.focus();
    return;
  }
  const button = $("download");
  button.disabled = true;
  button.textContent = "Sending…";
  const tab = await activeTab();
  const response = await sendToBackground({
    type: "fdmx:download",
    url,
    referer: tab?.url || url,
    title: tab?.title || "",
  });
  button.textContent = response?.ok ? "Queued in FDMX" : "Could not send";
  setTimeout(() => {
    button.disabled = false;
    button.textContent = "Download with FDMX";
  }, 1800);
  refreshStatus();
});

$("open").addEventListener("click", async () => {
  const response = await sendToBackground({ type: "fdmx:open" });
  if (!response?.ok) {
    statusEl.textContent = "Start FDMX first";
    statusEl.className = "pill off";
  }
});

$("scan").addEventListener("click", scan);

detect.addEventListener("change", () => {
  sendToBackground({ type: "fdmx:set-detection", enabled: detect.checked });
});

diagnostics.addEventListener("change", () => {
  chrome.storage.local.set({ fdmxDiagnostics: diagnostics.checked });
});
