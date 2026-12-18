// FDMX browser bridge background worker.
// Detects media requests, forwards downloads and detected streams to the desktop app.

const HOST = "com.fdmx.host";
const MANIFEST_RE = /\.(m3u8|mpd)(\?|#|$)/i;
const MEDIA_RE =
  /\.(m3u8|mpd|mp4|m4v|webm|mkv|mov|avi|flv|wmv|mpg|mpeg|3gp|ogv|mp3|m4a|aac|flac|ogg|oga|opus|wav|wma|aiff|mka)(\?|#|$)/i;
const EXT_RE = /\.[a-z0-9][a-z0-9+_]{0,15}$/i;
const SEGMENT_RE = /\.(ts|m4s)(\?|#|$)/i;
const SKIP_RE = /\.(css|js|png|jpe?g|gif|svg|webp|ico|woff2?|ttf|html?)(\?|#|$)/i;
const URL_HINT_RE = /(m3u8|mpd|manifest|playlist|videoplayback|format=(mp4|webm|m3u8|mpd)|mime=(video|audio))/i;

let lastMediaSent = new Map();
let detectionEnabled = true;
let takeoverEnabled = true;
let lastOfflineNotice = 0;

chrome.storage.local.get({ mediaDetection: true, takeoverDownloads: true }, (v) => {
  detectionEnabled = v.mediaDetection !== false;
  takeoverEnabled = v.takeoverDownloads !== false;
});

chrome.storage.onChanged.addListener((changes) => {
  if (changes.mediaDetection) detectionEnabled = changes.mediaDetection.newValue !== false;
  if (changes.takeoverDownloads) takeoverEnabled = changes.takeoverDownloads.newValue !== false;
});

function native(message) {
  return new Promise((resolve) => {
    try {
      chrome.runtime.sendNativeMessage(HOST, message, (response) => {
        if (chrome.runtime.lastError) {
          resolve({ ok: false, appRunning: false, error: chrome.runtime.lastError.message });
          return;
        }
        resolve(response || { ok: false, error: "empty response from FDMX" });
      });
    } catch (e) {
      resolve({ ok: false, appRunning: false, error: String(e) });
    }
  });
}

function notify(title, message) {
  try {
    chrome.notifications.create(
      "",
      { type: "basic", iconUrl: "icons/128.png", title, message },
      () => void chrome.runtime.lastError,
    );
  } catch {
    // notifications are best-effort
  }
}

function mediaMime(mime) {
  if (!mime) return false;
  const kind = mime.split(";")[0].trim().toLowerCase();
  if (kind === "application/vnd.apple.mpegurl" || kind === "application/x-mpegurl") return true;
  if (kind === "application/dash+xml") return true;
  return kind.startsWith("video/") || kind.startsWith("audio/");
}

function kindFor(url, mime) {
  const m = (mime || "").toLowerCase();
  if (m.includes("mpegurl")) return "hls";
  if (m.includes("dash+xml")) return "dash";
  if (/\.m3u8(\?|#|$)/i.test(url) || /m3u8/i.test(url)) return "hls";
  if (/\.mpd(\?|#|$)/i.test(url) || /\.mpd/i.test(url)) return "dash";
  if (m.startsWith("audio/") || /\.(mp3|m4a|aac|flac|ogg|opus|wav)(\?|#|$)/i.test(url)) return "audio";
  return "video";
}

function isMediaUrl(url) {
  if (!url || !/^https?:/i.test(url)) return false;
  if (SKIP_RE.test(url) || SEGMENT_RE.test(url)) return false;
  return MANIFEST_RE.test(url) || MEDIA_RE.test(url) || URL_HINT_RE.test(url);
}

function isStream(url, mime, kind) {
  const m = (mime || "").toLowerCase();
  return (
    kind === "hls" ||
    kind === "dash" ||
    MANIFEST_RE.test(url) ||
    m.includes("mpegurl") ||
    m.includes("dash+xml")
  );
}

function cookiesFor(url) {
  return new Promise((resolve) => {
    if (!/^https?:/i.test(url || "")) return resolve("");
    try {
      chrome.cookies.getAll({ url }, (cookies) => {
        if (chrome.runtime.lastError) return resolve("");
        const header = (cookies || [])
          .filter((c) => c && c.name)
          .map((c) => `${c.name}=${c.value}`)
          .join("; ");
        resolve(header);
      });
    } catch {
      resolve("");
    }
  });
}

function browserName() {
  const ua = navigator.userAgent;
  if (/Firefox\//.test(ua)) return "firefox";
  if (/Edg\//.test(ua)) return "edge";
  if (/OPR\//.test(ua)) return "opera";
  if (/Vivaldi\//.test(ua)) return "vivaldi";
  if (/LibreWolf\//.test(ua)) return "librewolf";
  return "chrome";
}

function mediaId(url) {
  return `${url}`;
}

function extensionFor(mime, url) {
  const m = (mime || "").toLowerCase();
  if (m.includes("webm")) return "webm";
  if (m.includes("matroska")) return "mkv";
  if (m.includes("quicktime")) return "mov";
  if (m.includes("mp4")) return "mp4";
  if (m.includes("mpeg") && m.startsWith("audio/")) return "mp3";
  if (m.includes("aac")) return "m4a";
  if (m.includes("flac")) return "flac";
  if (m.includes("ogg") || m.includes("opus")) return "ogg";
  if (m.includes("wav")) return "wav";
  const match = /\.([a-z0-9][a-z0-9+_]{0,15})(?:\?|#|$)/i.exec(url || "");
  return match ? match[1].toLowerCase() : "";
}

function withExtension(title, mime, url) {
  if (!title) return "";
  if (EXT_RE.test(title)) return title;
  const ext = extensionFor(mime, url);
  return ext ? `${title}.${ext}` : "";
}

async function reportMedia(entry) {
  if (!detectionEnabled || !entry || !entry.url) return;
  if (!/^https?:/i.test(entry.url)) return;
  if (entry.url.startsWith("blob:") || entry.url.startsWith("data:")) return;
  if (SKIP_RE.test(entry.url) || SEGMENT_RE.test(entry.url)) return;
  const mime = (entry.mime || "").toLowerCase();
  if (!mediaMime(mime) && !entry.kind && !isMediaUrl(entry.url)) return;
  if (!mediaMime(mime) && !isMediaUrl(entry.url) && !["hls", "dash", "video", "audio"].includes(entry.kind)) {
    return;
  }

  const key = mediaId(entry.url);
  const now = Date.now();
  const seen = lastMediaSent.get(key) || 0;
  if (now - seen < 120_000) return;

  const kind = entry.kind || kindFor(entry.url, entry.mime);

  const response = await native({
    type: "detected_media",
    id: entry.id || entry.url,
    url: entry.url,
    pageUrl: entry.pageUrl || "",
    title: entry.title || "",
    thumbnail: entry.thumbnail || "",
    mime: entry.mime || "",
    kind,
    size: entry.size || null,
    width: entry.width || null,
    height: entry.height || null,
    duration: entry.duration || null,
    hasAudio: entry.hasAudio ?? null,
    browser: browserName(),
    detectedAt: new Date().toISOString(),
  });

  if (response.ok) {
    lastMediaSent.set(key, now);
    if (lastMediaSent.size > 500) {
      for (const [k, t] of lastMediaSent) {
        if (now - t > 300_000) lastMediaSent.delete(k);
      }
    }
  }
  return response;
}

function pickVariant(probe) {
  const variants = Array.isArray(probe?.variants) ? probe.variants : [];
  return variants.find((v) => !v.audioOnly) || variants[0] || null;
}

function isVideoPage(url) {
  let parsed;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }
  if (!/^https?:$/i.test(parsed.protocol)) return false;
  const host = parsed.hostname.toLowerCase().replace(/^www\./, "");
  const path = parsed.pathname.toLowerCase();
  if (/\.(mp4|m4v|mov|webm|mkv|avi|flv|wmv|ts|mp3|m4a|aac|flac|ogg|opus|wav|zip|rar|7z|pdf|exe|msi|iso|jpe?g|png|gif|webp)$/i.test(path)) {
    return false;
  }
  const has = (suffix) => host === suffix || host.endsWith(`.${suffix}`);
  if (has("youtube.com") || has("youtube-nocookie.com")) {
    return /^\/(watch|shorts\/|live\/|embed\/)/.test(path);
  }
  if (has("youtu.be")) return path.length > 2;
  if (has("vimeo.com")) return /^\/\d+/.test(path);
  if (has("facebook.com")) return /^\/(watch|reel\/|videos\/|share\/)/.test(path);
  if (has("fb.watch")) return path.length > 2;
  if (has("instagram.com")) return /^\/(reel|p|tv)\//.test(path);
  if (has("tiktok.com")) return /\/(video\/|@[^/]+\/video\/)/.test(path);
  if (has("twitter.com") || has("x.com")) return /\/status\//.test(path);
  if (has("dailymotion.com")) return path.startsWith("/video/");
  if (has("dai.ly")) return path.length > 2;
  if (has("twitch.tv")) return /^\/(videos\/|clip\/)/.test(path);
  if (has("clips.twitch.tv")) return path.length > 2;
  if (has("soundcloud.com")) return path.length > 2;
  if (has("reddit.com")) return /\/(r\/.+\/comments\/|comments\/)/.test(path);
  if (has("bilibili.com")) return path.startsWith("/video/");
  if (has("rumble.com")) return path.startsWith("/v");
  if (has("odysee.com")) return path.startsWith("/@");
  if (has("streamable.com")) return path.length > 2;
  if (has("pinterest.com")) return path.startsWith("/pin/");
  if (has("linkedin.com")) return /^\/(posts|video)\//.test(path);
  return false;
}

async function sendSite(url, options) {
  const referer = options.referer || "";
  const pageUrl = options.pageUrl || referer || url;
  const response = await native({
    type: "add_site",
    url,
    referer,
    pageUrl,
    title: options.title || "",
    cookies: options.cookies ?? (await cookiesFor(url)),
    userAgent: options.userAgent || navigator.userAgent,
  });
  if (response.ok) {
    if (response.chooseQuality) {
      notify("FDMX", "Choose video quality in FDMX to finish the download.");
    } else {
      notify("FDMX", `Video queued: ${response.filename || options.title || url}`);
    }
  } else {
    notify("FDMX could not queue the video", response.error || "Open FDMX and try again.");
  }
  return response;
}

async function download(url, options = {}) {
  if (!url) return { ok: false, error: "no URL" };
  if (!/^https?:/i.test(url)) return { ok: false, error: "only http(s) links are supported" };
  const referer = options.referer || "";
  const pageUrl = options.pageUrl || referer || "";
  const userAgent = options.userAgent || navigator.userAgent;
  const cookies = options.cookies ?? (await cookiesFor(url));
  if (options.forceSite || (isVideoPage(url) && !options.mime && !options.kind)) {
    return sendSite(url, { referer, pageUrl, title: options.title, cookies, userAgent });
  }
  const kind = options.kind || kindFor(url, options.mime);

  if (isStream(url, options.mime, kind)) {
    const probe = await native({
      type: "probe_media",
      url,
      title: options.title || "",
      page: pageUrl,
      referer,
      cookies,
      userAgent,
    });
    if (!probe.ok) {
      notify("FDMX could not inspect this stream", probe.error || "Open FDMX and try again.");
      return probe;
    }
    const chosen = pickVariant(probe.probe);
    if (!chosen) {
      notify("FDMX found no downloadable quality", "This stream may be encrypted or DRM protected.");
      return { ok: false, error: "no downloadable variant" };
    }
    const response = await native({
      type: "add_media",
      url,
      variantId: chosen.id,
      kind: probe.probe.kind || kind,
      title: options.title || probe.probe.title || chosen.label,
      pageUrl,
      referer,
      cookies,
      userAgent,
    });
    if (response.ok) {
      notify("FDMX", `Video queued: ${response.filename || options.title || chosen.label}`);
    } else {
      notify("FDMX could not queue the video", response.error || "Open FDMX and try again.");
    }
    return response;
  }

  const response = await native({
    type: "add_download",
    url,
    referer,
    sourcePage: pageUrl,
    title: options.title || "",
    filename: options.filename || withExtension(options.title || "", options.mime, url),
    cookies,
    userAgent,
  });
  if (response.ok) {
    if (response.rename) {
      notify("FDMX", `Rename to start: ${response.filename || url}`);
    } else {
      notify("FDMX", `Download queued: ${response.filename || url}`);
    }
  } else if (response.appRunning === false && options.allowBrowserFallback !== false) {
    const fallbackName = options.filename || withExtension(options.title || "", options.mime, url);
    const fallback = await browserDownload(url, fallbackName);
    if (fallback.ok) {
      notify("FDMX is not running", "This download was started in your browser instead.");
      return { ...response, browserFallback: true };
    }
    notify("FDMX could not queue the download", response.error || "Open FDMX and try again.");
  } else {
    notify("FDMX could not queue the download", response.error || "Open FDMX and try again.");
  }
  return response;
}

function basename(path) {
  if (!path) return "";
  return path.split(/[\\/]/).filter(Boolean).pop() || "";
}

function realFilename(path) {
  const name = basename(path);
  if (!name) return "";
  if (!EXT_RE.test(name)) return "";
  if (/\.(crdownload|tmp|part)$/i.test(name)) return "";
  return name;
}

function browserDownload(url, filename) {
  return new Promise((resolve) => {
    try {
      const name = basename(filename || "");
      const safe = realFilename(name) && !/\.bin$/i.test(name) ? name : undefined;
      chrome.downloads.download({ url, filename: safe, saveAs: false }, (id) => {
        const error = chrome.runtime.lastError;
        resolve(error || !id ? { ok: false, error: error?.message || "browser download failed" } : { ok: true, id });
      });
    } catch (e) {
      resolve({ ok: false, error: String(e) });
    }
  });
}

function cancelDownload(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.cancel(id, () => {
        void chrome.runtime.lastError;
        try {
          chrome.downloads.erase({ id }, () => void chrome.runtime.lastError);
        } catch {
          // erasing is best-effort
        }
        resolve();
      });
    } catch {
      resolve();
    }
  });
}

async function takeOverBrowserDownload(item) {
  if (!takeoverEnabled || !item || !/^https?:/i.test(item.url || "")) return;
  if (item.byExtensionId) return;
  if (!["in_progress", "interrupted"].includes(item.state)) return;

  const status = await native({ type: "ping" });
  if (!status?.ok) {
    const now = Date.now();
    if (now - lastOfflineNotice > 30_000) {
      lastOfflineNotice = now;
      notify("FDMX is not running", "This download was left in the browser. Start FDMX to take over downloads.");
    }
    return;
  }

  const tab = await tabInfo(item.tabId);
  const pageUrl = tab?.url || item.referrer || item.url;
  const name = realFilename(item.filename);
  const mime = item.mime || "";
  const mediaDownload = /^(video|audio)\//i.test(mime) || MEDIA_RE.test(item.url);
  const response =
    mediaDownload && isVideoPage(pageUrl)
      ? await download(pageUrl, {
          referer: item.referrer || pageUrl,
          pageUrl,
          title: tab?.title || name || basename(pageUrl),
          cookies: await cookiesFor(pageUrl),
          forceSite: true,
          allowBrowserFallback: false,
        })
      : await download(item.url, {
          referer: item.referrer || pageUrl,
          pageUrl,
          title: tab?.title || name || basename(item.url),
          filename: name,
          mime,
          kind: kindFor(item.url, mime),
          cookies: await cookiesFor(item.url),
          allowBrowserFallback: false,
        });
  if (response?.ok) await cancelDownload(item.id);
}

// A browser download is cancelled only after the desktop app confirms it is
// running, so closing FDMX never loses a download.
if (chrome.downloads?.onCreated) {
  chrome.downloads.onCreated.addListener((item) => {
    void takeOverBrowserDownload(item);
  });
}

function tabInfo(tabId) {
  return new Promise((resolve) => {
    if (typeof tabId !== "number" || tabId < 0) return resolve(null);
    try {
      chrome.tabs.get(tabId, (tab) => {
        if (chrome.runtime.lastError) return resolve(null);
        resolve(tab || null);
      });
    } catch {
      resolve(null);
    }
  });
}

async function reportForDetails(details, entry) {
  const tab = await tabInfo(details.tabId);
  await reportMedia({
    ...entry,
    pageUrl: tab?.url || details.initiator || "",
    title: entry.title || tab?.title || "",
  });
}

function headerValue(headers, name) {
  const header = (headers || []).find((h) => h.name.toLowerCase() === name);
  return header?.value || "";
}

function filenameFromDisposition(value) {
  if (!value) return "";
  const star = /filename\*=(?:UTF-8'')?([^;]+)/i.exec(value);
  if (star) {
    try {
      return decodeURIComponent(star[1].trim().replace(/^"|"$/g, ""));
    } catch {
      return star[1].trim().replace(/^"|"$/g, "");
    }
  }
  const plain = /filename="?([^";]+)"?/i.exec(value);
  return plain ? plain[1].trim() : "";
}

chrome.runtime.onStartup.addListener(() => {
  // Wakes the service worker at browser startup so download takeover is
  // registered before the first browser download begins.
  chrome.storage.local.get({ takeoverDownloads: true }, (v) => {
    takeoverEnabled = v.takeoverDownloads !== false;
  });
});

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: "fdmx-link",
      title: "Download with FDMX",
      contexts: ["link", "image", "video", "audio"],
    });
    chrome.contextMenus.create({
      id: "fdmx-page",
      title: "Download this page with FDMX",
      contexts: ["page"],
    });
    chrome.contextMenus.create({
      id: "fdmx-collect",
      title: "Find media on this page in FDMX",
      contexts: ["page", "video", "audio"],
    });
  });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  const pageUrl = tab?.url || info.pageUrl || "";
  if (info.menuItemId === "fdmx-link") {
    download(info.linkUrl || info.srcUrl || "", {
      referer: pageUrl,
      pageUrl,
      title: tab?.title,
    });
    return;
  }
  if (info.menuItemId === "fdmx-page") {
    download(pageUrl, { referer: pageUrl, pageUrl, title: tab?.title });
    return;
  }
  if (info.menuItemId === "fdmx-collect") {
    if (!tab?.id) return;
    try {
      const found = await chrome.tabs.sendMessage(tab.id, { type: "fdmx:collect" });
      const list = found?.media || [];
      if (!list.length) {
        notify("FDMX", "No media streams were found on this page.");
        return;
      }
      for (const item of list) {
        await reportMedia({
          ...item,
          pageUrl,
          title: item.title || tab.title,
          browser: browserName(),
        });
      }
      notify(
        "FDMX",
        `${list.length} media item${list.length === 1 ? "" : "s"} sent to FDMX.`,
      );
    } catch (e) {
      notify("FDMX", `Could not scan this page: ${e}`);
    }
  }
});

// URL-based discovery for HLS/DASH and obvious media files.
chrome.webRequest.onBeforeRequest.addListener(
  (details) => {
    if (!detectionEnabled) return;
    if (details.type !== "media" && details.type !== "xmlhttprequest" && details.type !== "other") {
      return;
    }
    if (!isMediaUrl(details.url)) return;
    void reportForDetails(details, {
      url: details.url,
      mime: "",
      kind: kindFor(details.url, ""),
    });
  },
  { urls: ["<all_urls>"] },
);

// Header-based discovery catches extensionless media URLs (videoplayback, /stream?id=...).
chrome.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (!detectionEnabled) return;
    if (details.statusCode < 200 || details.statusCode >= 400) return;
    if (!["media", "xmlhttprequest", "other", "sub_frame"].includes(details.type)) return;
    if (SEGMENT_RE.test(details.url) || SKIP_RE.test(details.url)) return;

    const mime = headerValue(details.responseHeaders, "content-type").toLowerCase();
    if (!mediaMime(mime)) return;
    if (mime.includes("video/mp2t") || mime.includes("iso.segment")) return;

    const disposition = headerValue(details.responseHeaders, "content-disposition");
    const name = filenameFromDisposition(disposition);
    const length = Number(headerValue(details.responseHeaders, "content-length")) || null;

    void reportForDetails(details, {
      url: details.url,
      mime,
      title: name,
      size: length,
      kind: kindFor(details.url, mime),
    });
  },
  { urls: ["<all_urls>"] },
  ["responseHeaders"],
);

chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (!message || typeof message !== "object") return;
  if (message.type === "fdmx:download") {
    download(message.url, {
      referer: sender?.tab?.url || message.referer || "",
      pageUrl: sender?.tab?.url || message.pageUrl || message.referer || "",
      title: message.title || "",
      filename: message.filename || "",
      kind: message.kind || "",
      mime: message.mime || "",
    }).then(sendResponse);
    return true;
  }
  if (message.type === "fdmx:media" && message.media) {
    reportMedia(message.media);
    sendResponse({ ok: true });
    return false;
  }
  if (message.type === "fdmx:status") {
    native({ type: "ping" }).then(sendResponse);
    return true;
  }
  if (message.type === "fdmx:open") {
    native({ type: "open_app" }).then(sendResponse);
    return true;
  }
  if (message.type === "fdmx:get-detection") {
    sendResponse({ enabled: detectionEnabled });
    return false;
  }
  if (message.type === "fdmx:set-detection") {
    detectionEnabled = message.enabled !== false;
    chrome.storage.local.set({ mediaDetection: detectionEnabled });
    sendResponse({ ok: true });
    return false;
  }
  if (message.type === "fdmx:set-takeover") {
    takeoverEnabled = message.enabled !== false;
    chrome.storage.local.set({ takeoverDownloads: takeoverEnabled });
    sendResponse({ ok: true });
    return false;
  }
  return undefined;
});
