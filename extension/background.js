const HOST = "com.fdmx.host";
const MANIFEST_RE = /\.(m3u8|mpd)(\?|#|$)/i;
const MEDIA_RE =
  /\.(m3u8|mpd|mp4|m4v|webm|mkv|mov|avi|flv|wmv|mpg|mpeg|3gp|ogv|mp3|m4a|aac|flac|ogg|oga|opus|wav|wma|aiff|mka)(\?|#|$)/i;
const EXT_RE = /\.[a-z0-9][a-z0-9+_]{0,15}$/i;
const BLOCKED_EXTENSIONS = new Set(["bin", "com", "net", "org", "gov", "edu"]);
const SEGMENT_RE = /\.(ts|m4s)(\?|#|$)/i;
const SKIP_RE = /\.(css|js|png|jpe?g|gif|svg|webp|ico|woff2?|ttf|html?)(\?|#|$)/i;
const URL_HINT_RE = /(m3u8|mpd|manifest|playlist|videoplayback|format=(mp4|webm|m3u8|mpd)|mime=(video|audio))/i;

let lastMediaSent = new Map();
let detectionEnabled = true;
let diagnosticsEnabled = false;
let lastOfflineNotice = 0;
const pendingRequestBodies = new Map();
const blobHints = new Map();
const recentUrlTabs = new Map();
let recentPostRequests = [];
const activeTakeovers = new Set();
const browserFilenameSuggestions = new Map();

try {
  chrome.storage.local.remove("takeoverDownloads");
  chrome.storage.local.get({ mediaDetection: true, fdmxDiagnostics: false }, (v) => {
    detectionEnabled = v.mediaDetection !== false;
    diagnosticsEnabled = v.fdmxDiagnostics === true;
  });
  chrome.storage.onChanged.addListener((changes) => {
    if (changes.mediaDetection) detectionEnabled = changes.mediaDetection.newValue !== false;
    if (changes.fdmxDiagnostics) diagnosticsEnabled = changes.fdmxDiagnostics.newValue === true;
  });
} catch {
  // storage may not be ready at worker startup
}

function safeUrl(url) {
  return String(url || "").replace(/[?#].*$/, "");
}

function safeDiagnosticValue(value) {
  if (typeof value === "string") {
    return value.replace(/(https?:\/\/[^\s"'<>()]+)/gi, (url) => url.replace(/[?#].*$/, ""));
  }
  if (Array.isArray(value)) return value.map(safeDiagnosticValue);
  if (value && typeof value === "object") {
    const out = {};
    for (const [key, item] of Object.entries(value)) {
      if (/^(cookie|cookies|headers|authorization|body|postbody|password|token)$/i.test(key)) continue;
      out[key] = safeDiagnosticValue(item);
    }
    return out;
  }
  return value;
}

function diag(event, data = {}) {
  if (!diagnosticsEnabled) return;
  try {
    const safe = safeDiagnosticValue(data);
    console.debug("[FDMX diag]", event, safe);
    chrome.runtime.sendNativeMessage(
      HOST,
      { type: "diagnostic", event, data: safe, at: new Date().toISOString() },
      () => void chrome.runtime.lastError,
    );
  } catch {
    // diagnostics are best effort and must never affect downloads
  }
}

function native(message) {
  return new Promise((resolve) => {
    try {
      const payload =
        diagnosticsEnabled && message.type !== "diagnostic"
          ? { ...message, diagnostics: true }
          : message;
      chrome.runtime.sendNativeMessage(HOST, payload, (response) => {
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

function notify(title, message, key = title) {
  const now = Date.now();
  if (!notify._seen) notify._seen = new Map();
  if (now - (notify._seen.get(key) || 0) < 15000) return;
  notify._seen.set(key, now);
  try {
    chrome.notifications.create(
      "",
      { type: "basic", iconUrl: "icons/128.png", title, message, silent: true },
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
  if (/\.mpd(\?|#|$)/i.test(url)) return "dash";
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

function extensionFor(mime, url) {
  const m = (mime || "").toLowerCase().split(";")[0].trim();
  if (m === "image/jpeg" || m === "image/jpg") return "jpg";
  if (m === "image/png") return "png";
  if (m === "image/gif") return "gif";
  if (m === "image/webp") return "webp";
  if (m === "image/svg+xml") return "svg";
  if (m === "application/pdf") return "pdf";
  if (m === "application/zip" || m.includes("x-zip-compressed")) return "zip";
  if (m.includes("x-rar-compressed") || m.includes("vnd.rar")) return "rar";
  if (m.includes("7z-compressed")) return "7z";
  if (m.includes("gzip")) return "gz";
  if (m.includes("x-tar")) return "tar";
  if (m.includes("msdownload") || m.includes("x-msdos-program")) return "exe";
  if (m.includes("msi")) return "msi";
  if (m.includes("apk")) return "apk";
  if (m.includes("webm")) return "webm";
  if (m.includes("matroska")) return "mkv";
  if (m.includes("quicktime")) return "mov";
  if (m.includes("mp4")) return "mp4";
  if (m === "video/mpeg") return "mpeg";
  if (m === "audio/mpeg") return "mp3";
  if (m.includes("aac")) return "m4a";
  if (m.includes("flac")) return "flac";
  if (m.includes("ogg") || m.includes("opus")) return "ogg";
  if (m.includes("wav")) return "wav";
  if (m === "application/json") return "json";
  if (m === "text/plain") return "txt";
  if (m === "text/csv") return "csv";
  if (m === "text/html") return "html";
  try {
    const path = new URL(url || "", "https://invalid.local").pathname;
    const match = /\.([a-z0-9][a-z0-9+_]{0,15})$/i.exec(path);
    if (match) {
      const ext = match[1].toLowerCase();
      if (!BLOCKED_EXTENSIONS.has(ext)) return ext;
    }
  } catch {
    // ignore URL parse failures
  }
  return "bin";
}

function usableExtension(name) {
  const match = EXT_RE.exec((name || "").trim());
  if (!match) return "";
  const ext = match[0].slice(1).toLowerCase();
  return BLOCKED_EXTENSIONS.has(ext) ? "" : ext;
}

function withExtension(title, mime, url) {
  const clean = (title || "").trim().replace(/[\\/:*?"<>|]+/g, "_");
  if (!clean) return "";
  if (usableExtension(clean)) return clean;
  const ext = extensionFor(mime, url);
  const stem = clean.replace(/\.[a-z0-9+_]{1,16}$/i, "");
  return ext && !BLOCKED_EXTENSIONS.has(ext) ? `${stem}.${ext}` : stem;
}

function delay(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function reportMedia(entry) {
  if (!detectionEnabled || !entry || !entry.url) return;
  if (!/^https?:/i.test(entry.url)) return;
  if (SKIP_RE.test(entry.url) || SEGMENT_RE.test(entry.url)) return;
  const mime = (entry.mime || "").toLowerCase();
  if (!mediaMime(mime) && !entry.kind && !isMediaUrl(entry.url)) return;
  if (!mediaMime(mime) && !isMediaUrl(entry.url) && !["hls", "dash", "video", "audio"].includes(entry.kind)) {
    return;
  }
  const key = entry.url;
  const now = Date.now();
  const seen = lastMediaSent.get(key) || 0;
  if (now - seen < 120_000) return;
  const response = await native({
    type: "detected_media",
    id: entry.id || entry.url,
    url: entry.url,
    pageUrl: entry.pageUrl || "",
    title: entry.title || "",
    thumbnail: entry.thumbnail || "",
    mime: entry.mime || "",
    kind: entry.kind || kindFor(entry.url, entry.mime),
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
        if (now - t > 300000) lastMediaSent.delete(k);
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
  if (has("youtube.com") || has("youtube-nocookie.com")) return /^\/(watch|shorts\/|live\/|embed\/)/.test(path);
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
  if (!response.ok && !options.quiet) {
    notify("FDMX could not queue the video", response.error || "The download was left in the browser.", "site-failed");
  }
  return response;
}

async function download(url, options = {}) {
  if (!url) return { ok: false, error: "no URL" };
  if (/^blob:/i.test(url) || /^data:/i.test(url)) {
    return captureBlobUrl(url, options);
  }
  if (!/^https?:/i.test(url)) return { ok: false, error: "only http(s) links are supported" };
  const referer = options.referer || "";
  const pageUrl = options.pageUrl || referer || "";
  const userAgent = options.userAgent || navigator.userAgent;
  const cookies = options.cookies ?? (await cookiesFor(url));
  const hasPost = Boolean(options.post && options.post.body);
  if (!hasPost && !options.skipSite && (options.forceSite || (isVideoPage(url) && !options.mime && !options.kind))) {
    return sendSite(url, {
      referer,
      pageUrl,
      title: options.title,
      cookies,
      userAgent,
      quiet: options.quiet,
    });
  }
  const kind = options.kind || (hasPost ? "http" : kindFor(url, options.mime));
  if (isStream(url, options.mime, kind) && !hasPost) {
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
      const fallback = await browserFallback(url, options, probe);
      if (fallback) return fallback;
      if (!options.quiet && probe.appRunning !== false) {
        notify("FDMX could not inspect this stream", probe.error || "Open FDMX and try again.", "probe-failed");
      }
      return probe;
    }
    const chosen = pickVariant(probe.probe);
    if (!chosen) {
      const failure = { ok: false, error: "no downloadable variant", appRunning: true };
      const fallback = await browserFallback(url, options, failure);
      if (fallback) return fallback;
      if (!options.quiet) notify("FDMX found no downloadable quality", "This stream may be encrypted or DRM protected.", "no-variant");
      return failure;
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
    if (!response.ok) {
      const fallback = await browserFallback(url, options, response);
      if (fallback) return fallback;
      if (!options.quiet) {
        notify("FDMX could not queue the video", response.error || "Open FDMX and try again.", "media-failed");
      }
    }
    return response;
  }
  const explicitName = (options.filename || "").trim();
  const request = {
    type: "add_download",
    url,
    referer,
    sourcePage: pageUrl,
    title: options.title || "",
    cookies,
    userAgent,
  };
  if (explicitName) request.filename = explicitName;
  request.filenameSource = explicitName
    ? options.filenameSource || "browser"
    : options.filenameSource || "url";
  if (options.verify) request.verify = true;
  if (hasPost) {
    request.method = "POST";
    request.body = options.post.body;
    request.contentType = options.post.contentType || "application/x-www-form-urlencoded";
  }
  diag("download_request", {
    url: safeUrl(url),
    source: request.filenameSource,
    verify: Boolean(request.verify),
    method: hasPost ? "POST" : "GET",
    filename: explicitName || "",
    browserFilename: options.browserFilename || "",
    browserSuggestedFilename: options.browserSuggestedFilename || "",
    title: options.title || "",
    hasCookies: Boolean(cookies),
    hasPost: hasPost,
    postType: hasPost ? request.contentType : "",
  });
  const response = await native(request);
  diag("download_response", {
    url: safeUrl(url),
    ok: Boolean(response.ok),
    error: response.error || "",
    pending: Boolean(response.pending),
    browserFallback: Boolean(response.browserFallback),
    savedFilename: response.filename || "",
  });
  if (response.ok) return response;
  const fallback = await browserFallback(url, options, response);
  if (fallback) return fallback;
  if (!options.quiet) {
    notify("FDMX could not queue the download", response.error || "Open FDMX and try again.", "download-failed");
  }
  return response;
}

async function browserFallback(url, options, response) {
  if (options.allowBrowserFallback === false) return null;
  if (options.post && options.post.body) return null;
  const fallback = await browserDownload(
    url,
    options.filename || withExtension(options.title || "", options.mime, url),
  );
  if (!fallback.ok) return null;
  if (!options.quiet) {
    notify(
      response?.appRunning === false ? "FDMX is unavailable" : "FDMX could not take this download",
      "The download was started in the browser instead.",
      "app-fallback",
    );
  }
  return { ...response, ok: true, browserFallback: true, browserId: fallback.id };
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

function cleanBrowserFilename(path) {
  const name = basename(path);
  if (!name) return "";
  if (/\.(crdownload|tmp|part)$/i.test(name)) return "";
  return name;
}

function rememberBrowserSuggestion(item) {
  if (!item || typeof item.id !== "number") return;
  const filename = cleanBrowserFilename(item.filename);
  if (!filename) return;
  const now = Date.now();
  for (const [id, entry] of browserFilenameSuggestions) {
    if (now - entry.at > 60000) browserFilenameSuggestions.delete(id);
  }
  browserFilenameSuggestions.set(item.id, {
    filename,
    url: safeUrl(item.url || ""),
    finalUrl: safeUrl(item.finalUrl || ""),
    at: now,
  });
  diag("browser_filename_determined", {
    downloadId: item.id,
    browserFilename: filename,
    url: safeUrl(item.finalUrl || item.url || ""),
    mime: item.mime || "",
  });
}

async function waitForBrowserSuggestion(id, timeoutMs = 350) {
  const immediate = browserFilenameSuggestions.get(id);
  if (immediate) {
    browserFilenameSuggestions.delete(id);
    return immediate;
  }
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    await new Promise((resolve) => setTimeout(resolve, 25));
    const suggestion = browserFilenameSuggestions.get(id);
    if (suggestion) {
      browserFilenameSuggestions.delete(id);
      return suggestion;
    }
  }
  return null;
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

function pauseDownload(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.pause(id, () => {
        void chrome.runtime.lastError;
        resolve();
      });
    } catch {
      resolve();
    }
  });
}

function resumeDownload(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.resume(id, () => {
        void chrome.runtime.lastError;
        resolve();
      });
    } catch {
      resolve();
    }
  });
}

function cancelDownload(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.cancel(id, () => {
        void chrome.runtime.lastError;
        resolve();
      });
    } catch {
      resolve();
    }
  });
}

function eraseDownload(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.erase({ id }, () => {
        void chrome.runtime.lastError;
        resolve();
      });
    } catch {
      resolve();
    }
  });
}

function removeDownloadFile(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.removeFile(id, () => {
        void chrome.runtime.lastError;
        resolve();
      });
    } catch {
      resolve();
    }
  });
}

async function discardBrowserDownload(id, wasComplete) {
  if (wasComplete) {
    await removeDownloadFile(id);
    await eraseDownload(id);
    return;
  }
  await cancelDownload(id);
  await removeDownloadFile(id);
  await eraseDownload(id);
}

async function releaseBrowserDownload(id, wasComplete) {
  if (wasComplete) return;
  await resumeDownload(id);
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

function sendTabMessage(tabId, message, timeoutMs = 300000) {
  return new Promise((resolve) => {
    if (typeof tabId !== "number" || tabId < 0) {
      resolve({ ok: false, error: "the download is not linked to a browser tab" });
      return;
    }
    let settled = false;
    const timer = setTimeout(() => {
      if (!settled) {
        settled = true;
        resolve({ ok: false, error: "timed out while capturing the download in the page" });
      }
    }, timeoutMs);
    try {
      chrome.tabs.sendMessage(tabId, message, (response) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        if (chrome.runtime.lastError) {
          resolve({ ok: false, error: chrome.runtime.lastError.message });
          return;
        }
        resolve(response || { ok: false, error: "the page did not respond" });
      });
    } catch (e) {
      settled = true;
      clearTimeout(timer);
      resolve({ ok: false, error: String(e) });
    }
  });
}

async function activeTabId() {
  return new Promise((resolve) => {
    try {
      chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => resolve(tabs?.[0]?.id));
    } catch {
      resolve(undefined);
    }
  });
}

function getDownloadItem(id) {
  return new Promise((resolve) => {
    try {
      chrome.downloads.search({ id }, (items) => {
        if (chrome.runtime.lastError) return resolve(null);
        resolve(items?.[0] || null);
      });
    } catch {
      resolve(null);
    }
  });
}

async function captureBlobUrl(url, options = {}) {
  const tabId = typeof options.tabId === "number" ? options.tabId : await activeTabId();
  const tab = await tabInfo(tabId);
  const pageUrl = options.pageUrl || tab?.url || options.referer || "";
  const hint = blobHints.get(url);
  if (hint) blobHints.delete(url);
  const hinted = hint && Date.now() - hint.at < 60000 ? hint.filename : "";
  const filename =
    hinted ||
    options.filename ||
    withExtension(options.title || tab?.title || "download", options.mime || "", url);
  const begin = await native({
    type: "begin_upload",
    url,
    filename,
    title: options.title || tab?.title || "",
    mime: options.mime || "",
    referer: options.referer || pageUrl,
    sourcePage: pageUrl,
    userAgent: navigator.userAgent,
    cookies: await cookiesFor(pageUrl),
  });
  if (!begin.ok) return begin;
  const uploadId = begin.uploadId;
  const relayed = await sendTabMessage(tabId, {
    type: "fdmx:relay-blob",
    url,
    uploadUrl: begin.uploadUrl,
    uploadId,
    mime: options.mime || "",
    filename: begin.filename || filename,
  });
  if (!relayed.ok) {
    await native({ type: "cancel_upload", id: uploadId });
    return {
      ok: false,
      appRunning: true,
      error: relayed.error || "could not read the browser-generated file",
    };
  }
  return {
    ok: true,
    appRunning: true,
    id: relayed.id || uploadId,
    filename: relayed.filename || begin.filename || filename,
    uploaded: true,
  };
}

function formDataToParams(formData) {
  const params = new URLSearchParams();
  for (const [key, values] of Object.entries(formData || {})) {
    const list = Array.isArray(values) ? values : [values];
    for (const value of list) params.append(key, String(value));
  }
  return params.toString();
}

function decodeBytes(bytes) {
  try {
    return new TextDecoder("utf-8", { fatal: false }).decode(bytes);
  } catch {
    return "";
  }
}

function buildPostBody(pending, contentType) {
  const type = (contentType || "").toLowerCase();
  if (type.includes("multipart/form-data")) return null;
  if (pending.formData && (!type || type.includes("application/x-www-form-urlencoded"))) {
    const body = formDataToParams(pending.formData);
    return body.length <= 1_000_000 ? body : null;
  }
  if (!pending.raw) return null;
  if (type.includes("application/x-www-form-urlencoded") || type.includes("text/") || type.includes("json") || type.includes("xml")) {
    const body = decodeBytes(pending.raw);
    return body.length <= 1_000_000 ? body : null;
  }
  return null;
}

function prunePostRequests() {
  const now = Date.now();
  recentPostRequests = recentPostRequests.filter((r) => now - r.at < 30000).slice(-40);
  for (const [id, pending] of pendingRequestBodies) {
    if (now - pending.at > 15000) pendingRequestBodies.delete(id);
  }
}

if (chrome.webRequest?.onBeforeRequest) {
  chrome.webRequest.onBeforeRequest.addListener(
    (details) => {
      if (typeof details.tabId !== "number" || details.tabId < 0) return;
      if (!["main_frame", "sub_frame", "object", "xmlhttprequest", "other"].includes(details.type)) return;
      const now = Date.now();
      recentUrlTabs.set(details.url, { tabId: details.tabId, at: now });
      for (const [url, entry] of recentUrlTabs) {
        if (now - entry.at > 60000) recentUrlTabs.delete(url);
      }
      if (recentUrlTabs.size > 200) {
        const oldest = recentUrlTabs.keys().next().value;
        if (oldest !== undefined) recentUrlTabs.delete(oldest);
      }
    },
    { urls: ["<all_urls>"], types: ["main_frame", "sub_frame", "object", "xmlhttprequest", "other"] },
  );
}

if (chrome.webRequest?.onBeforeRequest) {
  chrome.webRequest.onBeforeRequest.addListener(
    (details) => {
      if (details.method !== "POST" || !details.requestBody) return;
      if (!["main_frame", "sub_frame", "object", "xmlhttprequest", "other"].includes(details.type)) return;
      const body = details.requestBody;
      let raw = null;
      const first = Array.isArray(body.raw) ? body.raw[0] : null;
      if (first && first.bytes) {
        const bytes = new Uint8Array(first.bytes);
        if (bytes.length <= 1_000_000) raw = bytes;
      }
      pendingRequestBodies.set(details.requestId, {
        url: details.url,
        tabId: details.tabId,
        at: Date.now(),
        formData: body.formData || null,
        raw,
      });
      prunePostRequests();
    },
    { urls: ["<all_urls>"], types: ["main_frame", "sub_frame", "object", "xmlhttprequest", "other"] },
    ["requestBody"],
  );
}

function headerValue(headers, name) {
  const header = (headers || []).find((h) => h.name.toLowerCase() === name);
  return header?.value || "";
}

if (chrome.webRequest?.onBeforeSendHeaders) {
  chrome.webRequest.onBeforeSendHeaders.addListener(
    (details) => {
      if (details.method !== "POST") return;
      const pending = pendingRequestBodies.get(details.requestId);
      if (!pending) return;
      pendingRequestBodies.delete(details.requestId);
      const contentType = headerValue(details.requestHeaders, "content-type");
      const body = buildPostBody(pending, contentType);
      if (body === null) {
        const type = (contentType || "").toLowerCase();
        recentPostRequests.push({
          url: details.url,
          originalUrl: pending.url,
          tabId: details.tabId,
          unreplayable: true,
          reason: type.includes("multipart/form-data")
            ? "multipart form uploads cannot be replayed by FDMX"
            : "the request body could not be captured for FDMX",
          at: Date.now(),
        });
        prunePostRequests();
        return;
      }
      recentPostRequests.push({
        url: details.url,
        originalUrl: pending.url,
        tabId: details.tabId,
        method: "POST",
        body,
        contentType: contentType || "application/x-www-form-urlencoded",
        at: Date.now(),
      });
      prunePostRequests();
    },
    { urls: ["<all_urls>"], types: ["main_frame", "sub_frame", "object", "xmlhttprequest", "other"] },
    ["requestHeaders"],
  );
}

function findPostRequest(item) {
  prunePostRequests();
  const url = item.url || "";
  const finalUrl = item.finalUrl || "";
  const index = recentPostRequests.findIndex(
    (r) => r.url === url || r.url === finalUrl || r.originalUrl === url || r.originalUrl === finalUrl,
  );
  if (index < 0) return null;
  const [record] = recentPostRequests.splice(index, 1);
  return record;
}

async function resolveTabId(item, post) {
  if (typeof item?.tabId === "number" && item.tabId >= 0) return item.tabId;
  if (typeof post?.tabId === "number" && post.tabId >= 0) return post.tabId;
  const now = Date.now();
  for (const url of [item?.finalUrl, item?.url]) {
    const entry = url ? recentUrlTabs.get(url) : null;
    if (entry && now - entry.at < 60000) return entry.tabId;
  }
  if (/^(blob:|data:)/i.test(item?.url || "")) return activeTabId();
  return undefined;
}

async function takeOverBrowserDownload(item) {
  const id = item.id;
  let completeAlready = item.state === "complete";
  if (!completeAlready && item.state === "in_progress") {
    await pauseDownload(id);
    const refreshed = await getDownloadItem(id);
    if (refreshed) {
      item = refreshed;
      if (refreshed.state === "complete") completeAlready = true;
    }
  }
  let response = { ok: false, error: "the download could not be handed to FDMX" };
  try {
    const post = findPostRequest(item);
    const tabId = await resolveTabId(item, post);
    const tab = await tabInfo(tabId);
    const pageUrl = tab?.url || item.referrer || "";
    const itemFilename = cleanBrowserFilename(item.filename);
    const suggested = chrome.downloads?.onDeterminingFilename
      ? await waitForBrowserSuggestion(id)
      : null;
    const suggestedFilename = suggested?.filename || "";
    const browserFilename = suggestedFilename || itemFilename;
    diag("takeover", {
      url: safeUrl(item.finalUrl || item.url),
      state: item.state,
      hasFinalUrl: Boolean(item.finalUrl && item.finalUrl !== item.url),
      tabLinked: Boolean(tabId),
      hasTab: Boolean(tab),
      postReplayable: post ? !post.unreplayable : null,
      postReason: post?.reason || "",
      browserFilename: itemFilename,
      browserSuggestedFilename: suggestedFilename,
      browserFilenamePresent: Boolean(browserFilename),
    });
    if (/^blob:/i.test(item.url || "") || /^data:/i.test(item.url || "")) {
      response = await captureBlobUrl(item.url, {
        tabId,
        pageUrl,
        referer: item.referrer || pageUrl,
        title: tab?.title || "",
        filename: browserFilename,
        browserFilename: itemFilename,
        browserSuggestedFilename: suggestedFilename,
        mime: item.mime || "",
        quiet: true,
      });
    } else if (post?.unreplayable) {
      response = { ok: false, appRunning: true, error: post.reason };
    } else {
      const targetUrl = post?.url || item.finalUrl || item.url;
      const name = browserFilename;
      const mime = item.mime || "";
      const mediaDownload = /^(video|audio)\//i.test(mime) || MEDIA_RE.test(item.url);
      if (!post && mediaDownload && isVideoPage(pageUrl)) {
        response = await download(pageUrl, {
          referer: item.referrer || pageUrl,
          pageUrl,
          title: tab?.title || name || basename(pageUrl),
          cookies: await cookiesFor(pageUrl),
          forceSite: true,
          allowBrowserFallback: false,
          quiet: true,
          tabId,
        });
      } else {
        response = await download(targetUrl, {
          referer: item.referrer || pageUrl,
          pageUrl,
          title: tab?.title || name || basename(targetUrl),
          filename: name,
          browserFilename: itemFilename,
          browserSuggestedFilename: suggestedFilename,
          filenameSource: "browser",
          verify: !post,
          mime,
          kind: post ? "http" : kindFor(targetUrl, mime),
          cookies: await cookiesFor(targetUrl),
          post,
          skipSite: Boolean(post),
          allowBrowserFallback: false,
          quiet: true,
          tabId,
        });
      }
    }
  } catch (e) {
    response = { ok: false, appRunning: false, error: String(e) };
  }
  diag("takeover_result", {
    url: safeUrl(item.finalUrl || item.url),
    ok: Boolean(response?.ok),
    error: response?.error || "",
    keptInBrowser: !response?.ok,
    savedFilename: response?.filename || "",
  });
  if (response?.ok) {
    await discardBrowserDownload(id, completeAlready);
    return response;
  }
  await releaseBrowserDownload(id, completeAlready);
  const now = Date.now();
  if (now - lastOfflineNotice > 30000) {
    lastOfflineNotice = now;
    notify(
      "FDMX could not take this download",
      "The download was kept in the browser so nothing was lost.",
      "takeover-fallback",
    );
  }
  return response;
}

if (chrome.downloads?.onCreated) {
  chrome.downloads.onCreated.addListener((item) => {
    if (!item || activeTakeovers.has(item.id)) return;
    if (item.byExtensionId) return;
    const url = item.url || "";
    if (!/^(https?:|blob:|data:)/i.test(url)) return;
    activeTakeovers.add(item.id);
    void takeOverBrowserDownload(item).finally(() => activeTakeovers.delete(item.id));
  });
}

if (chrome.downloads?.onDeterminingFilename) {
  chrome.downloads.onDeterminingFilename.addListener((item, suggest) => {
    try {
      if (item && !item.byExtensionId) {
        rememberBrowserSuggestion(item);
      }
    } catch {
      // never let diagnostics block the browser's filename decision
    }
    try {
      suggest();
    } catch {
      // ignore suggestion errors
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
  try {
    browserFilenameSuggestions.clear();
    chrome.storage.local.remove("takeoverDownloads");
  } catch {
    // ignore storage errors
  }
});

chrome.runtime.onInstalled.addListener(() => {
  try {
    browserFilenameSuggestions.clear();
    chrome.storage.local.remove("takeoverDownloads");
  } catch {
    // ignore storage errors
  }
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
      tabId: tab?.id,
    });
    return;
  }
  if (info.menuItemId === "fdmx-page") {
    download(pageUrl, { referer: pageUrl, pageUrl, title: tab?.title, tabId: tab?.id });
    return;
  }
  if (info.menuItemId === "fdmx-collect") {
    if (!tab?.id) return;
    try {
      const found = await chrome.tabs.sendMessage(tab.id, { type: "fdmx:collect" });
      const list = found?.media || [];
      if (!list.length) {
        notify("FDMX", "No media streams were found on this page.", "collect-empty");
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
      notify("FDMX", `${list.length} media item${list.length === 1 ? "" : "s"} sent to FDMX.`, "collect-done");
    } catch (e) {
      notify("FDMX", `Could not scan this page: ${e}`, "collect-error");
    }
  }
});

chrome.webRequest.onBeforeRequest.addListener(
  (details) => {
    if (!detectionEnabled) return;
    if (details.type !== "media" && details.type !== "xmlhttprequest" && details.type !== "other") return;
    if (!isMediaUrl(details.url)) return;
    void reportForDetails(details, {
      url: details.url,
      mime: "",
      kind: kindFor(details.url, ""),
    });
  },
  { urls: ["<all_urls>"] },
);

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
      filenameSource: message.filenameSource || "url",
      kind: message.kind || "",
      mime: message.mime || "",
      tabId: sender?.tab?.id,
    }).then(sendResponse);
    return true;
  }
  if (message.type === "fdmx:media" && message.media) {
    reportMedia(message.media);
    sendResponse({ ok: true });
    return false;
  }
  if (message.type === "fdmx:blob-hint") {
    if (message.url) {
      blobHints.set(message.url, { filename: message.filename || "", at: Date.now() });
      if (blobHints.size > 100) {
        const cutoff = Date.now() - 60000;
        for (const [key, value] of blobHints) {
          if (value.at < cutoff) blobHints.delete(key);
        }
      }
    }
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
    try {
      chrome.storage.local.remove("takeoverDownloads");
    } catch {
      // ignore
    }
    sendResponse({ ok: true, alwaysOn: true });
    return false;
  }
  if (message.type === "fdmx:keepalive") {
    sendResponse({ ok: true });
    return false;
  }
  return undefined;
});
