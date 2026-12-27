(() => {
  if (window.__fdmxContentLoaded) return;
  window.__fdmxContentLoaded = true;

  const STREAM_RE = /\.(m3u8|mpd)(\?|#|$)/i;
  const AUDIO_RE = /\.(mp3|m4a|aac|flac|ogg|opus|wav)(\?|#|$)/i;
  const DOWNLOAD_EXTENSIONS = new Set([
    "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst",
    "exe", "msi", "msix", "appx", "apk", "ipa", "dmg", "pkg", "deb", "rpm", "appimage",
    "iso", "img", "vhd", "vhdx", "bin",
    "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "3gp", "ogv",
    "mp3", "m4a", "aac", "flac", "ogg", "oga", "opus", "wav", "wma", "aiff",
    "m3u8", "mpd", "torrent",
  ]);
  const knownBlobs = new Set();
  const blobInfo = new Map();
  const pendingBlobRequests = new Map();
  let hookReady = false;
  let requestSeq = 0;

  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || data.source !== "fdmx-blob-hook") return;
    if (data.type === "hook-ready") {
      hookReady = true;
    } else if (data.type === "created" && data.url) {
      hookReady = true;
      knownBlobs.add(data.url);
      blobInfo.set(data.url, { mime: data.mime || "", size: data.size || 0 });
    } else if (data.type === "released" && data.url) {
      knownBlobs.delete(data.url);
      blobInfo.delete(data.url);
    } else if (data.type === "blob" && data.requestId) {
      const resolve = pendingBlobRequests.get(data.requestId);
      if (resolve) {
        pendingBlobRequests.delete(data.requestId);
        resolve(data.blob || null);
      }
    }
  });

  function pingHook() {
    try {
      window.postMessage({ source: "fdmx-content", type: "hook-ping" }, "*");
    } catch {
      // ignore
    }
  }
  pingHook();
  setTimeout(pingHook, 250);
  setTimeout(pingHook, 1000);

  function requestBlobFromHook(url, timeout = 1500) {
    if (!hookReady && !knownBlobs.has(url)) return Promise.resolve(null);
    return new Promise((resolve) => {
      const requestId = `fdmx-${Date.now()}-${++requestSeq}`;
      const timer = setTimeout(() => {
        pendingBlobRequests.delete(requestId);
        resolve(null);
      }, timeout);
      pendingBlobRequests.set(requestId, (blob) => {
        clearTimeout(timer);
        resolve(blob);
      });
      try {
        window.postMessage({ source: "fdmx-content", type: "get-blob", url, requestId }, "*");
      } catch {
        clearTimeout(timer);
        pendingBlobRequests.delete(requestId);
        resolve(null);
      }
    });
  }

  function releaseBlob(url) {
    knownBlobs.delete(url);
    blobInfo.delete(url);
    try {
      window.postMessage({ source: "fdmx-content", type: "release", url }, "*");
    } catch {
      // ignore
    }
  }

  async function readBlobForUpload(url) {
    if (url.startsWith("blob:")) {
      const cached = await requestBlobFromHook(url);
      if (cached) return cached;
    }
    const response = await fetch(url, { credentials: "include" });
    if (!response.ok) throw new Error(`could not read the browser file (${response.status})`);
    return await response.blob();
  }

  async function relayBlob(message) {
    const keepalive = setInterval(() => {
      try {
        chrome.runtime.sendMessage({ type: "fdmx:keepalive" }, () => void chrome.runtime.lastError);
      } catch {
        // ignore
      }
    }, 15000);
    try {
      const blob = await readBlobForUpload(message.url);
      const mime = blob.type || message.mime || "application/octet-stream";
      let response;
      try {
        response = await fetch(message.uploadUrl, {
          method: "PUT",
          headers: { "Content-Type": mime },
          body: blob,
        });
      } catch (e) {
        throw new Error(`could not reach FDMX: ${e}`);
      }
      const data = await response.json().catch(() => ({}));
      if (!response.ok || !data.ok) {
        throw new Error(data.error || `FDMX rejected the file (${response.status})`);
      }
      releaseBlob(message.url);
      return {
        ok: true,
        id: data.id,
        filename: data.filename,
        totalBytes: data.totalBytes,
      };
    } finally {
      clearInterval(keepalive);
    }
  }

  function absolute(url) {
    try {
      return new URL(url, location.href).href;
    } catch {
      return "";
    }
  }

  function kindFor(url) {
    if (/\.m3u8(\?|#|$)/i.test(url)) return "hls";
    if (/\.mpd(\?|#|$)/i.test(url)) return "dash";
    if (AUDIO_RE.test(url)) return "audio";
    return "video";
  }

  function collect() {
    const found = new Map();
    const add = (url, extra = {}) => {
      const abs = absolute(url);
      if (!abs || abs.startsWith("blob:") || abs.startsWith("data:")) return;
      const current = found.get(abs);
      found.set(abs, {
        url: abs,
        pageUrl: location.href,
        title: extra.title || document.title || "",
        thumbnail: extra.thumbnail || "",
        width: extra.width || null,
        height: extra.height || null,
        duration: Number.isFinite(extra.duration) ? extra.duration : null,
        hasAudio: extra.hasAudio ?? null,
        kind: kindFor(abs),
        mime: extra.mime || "",
      });
    };

    for (const video of document.querySelectorAll("video")) {
      const url = video.currentSrc || video.src;
      if (url) {
        add(url, {
          title: video.title || video.getAttribute("aria-label") || "",
          thumbnail: video.poster || "",
          width: video.videoWidth || null,
          height: video.videoHeight || null,
          duration: video.duration,
          hasAudio: typeof video.mozHasAudio === "boolean" ? video.mozHasAudio : null,
        });
      }
      for (const source of video.querySelectorAll("source")) {
        if (source.src) add(source.src, {});
      }
    }
    for (const audio of document.querySelectorAll("audio")) {
      const url = audio.currentSrc || audio.src;
      if (url) add(url, { title: audio.title || "", duration: audio.duration });
      for (const source of audio.querySelectorAll("source")) {
        if (source.src) add(source.src, {});
      }
    }

    try {
      for (const entry of performance.getEntriesByType("resource")) {
        const name = entry.name || "";
        if (
          STREAM_RE.test(name) ||
          AUDIO_RE.test(name) ||
          /\.(mp4|webm)(\?|#|$)/i.test(name) ||
          /(m3u8|mpd|manifest|playlist|videoplayback)/i.test(name)
        ) {
          add(name, { size: entry.transferSize || null });
        }
      }
    } catch {
      // performance API can be unavailable in sandboxed frames
    }

    for (const meta of document.querySelectorAll(
      'meta[property="og:video"], meta[property="og:video:url"], meta[property="og:video:secure_url"], meta[name="twitter:player:stream"]',
    )) {
      const url = meta.getAttribute("content");
      if (url) add(url, { title: document.title });
    }
    return Array.from(found.values());
  }

  function report(items) {
    if (!items.length) return;
    try {
      for (const item of items) {
        chrome.runtime.sendMessage({ type: "fdmx:media", media: item });
      }
    } catch {
      // extension context may be gone after reload
    }
  }

  setTimeout(() => report(collect()), 1500);

  chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    if (message?.type === "fdmx:collect") {
      sendResponse({ media: collect() });
      return false;
    }
    if (message?.type === "fdmx:relay-blob") {
      const url = message.url || "";
      const isTop = window === window.top;
      if (url.startsWith("blob:")) {
        const known = knownBlobs.has(url);
        if (!isTop && hookReady && !known) return false;
        if (!hookReady && !isTop) return false;
        const run = () =>
          relayBlob(message)
            .then(sendResponse)
            .catch((e) => sendResponse({ ok: false, error: String((e && e.message) || e) }));
        if (hookReady && !known && isTop) {
          setTimeout(run, 800);
        } else {
          run();
        }
        return true;
      }
      if (url.startsWith("data:")) {
        if (!isTop) return false;
        relayBlob(message)
          .then(sendResponse)
          .catch((e) => sendResponse({ ok: false, error: String((e && e.message) || e) }));
        return true;
      }
      return false;
    }
    return undefined;
  });

  function anchorFilename(anchor, href) {
    const explicit = (anchor.getAttribute("download") || "").trim();
    if (explicit) return explicit;
    try {
      return decodeURIComponent(new URL(href).pathname.split("/").pop() || "");
    } catch {
      return "";
    }
  }

  function hasDownloadableExtension(href) {
    try {
      const url = new URL(href);
      if (!/^https?:$/i.test(url.protocol)) return false;
      if (/\/(?:releases\/tag|releases\/latest|tag)\/[^/]+\/?$/i.test(url.pathname)) return false;
      if (/\/releases\/latest\/?$/i.test(url.pathname)) return false;
      const last = url.pathname.split("/").filter(Boolean).pop() || "";
      const match = /\.([a-z0-9][a-z0-9+_-]{0,12})$/i.exec(last);
      return Boolean(match && DOWNLOAD_EXTENSIONS.has(match[1].toLowerCase()));
    } catch {
      return false;
    }
  }

  function isDownloadAnchor(anchor, href) {
    if (anchor.hasAttribute("download")) return true;
    if (!/^https?:/i.test(href)) return false;
    return hasDownloadableExtension(href);
  }

  window.addEventListener(
    "click",
    (event) => {
      if (event.defaultPrevented || event.button !== 0) return;
      const anchor = event.target?.closest?.("a[href]");
      if (!anchor) return;
      const href = anchor.href;
      if (!href || href.startsWith("javascript:")) return;
      if (href.startsWith("blob:") || href.startsWith("data:")) {
        if (event.button === 0 && anchor.hasAttribute("download")) {
          try {
            chrome.runtime.sendMessage({
              type: "fdmx:blob-hint",
              url: href,
              filename: (anchor.getAttribute("download") || "").trim(),
            });
          } catch {
            // ignore
          }
        }
        return;
      }
      const manual = event.altKey;
      if (!manual) {
        if (event.ctrlKey || event.metaKey || event.shiftKey) return;
        if (!isDownloadAnchor(anchor, href)) return;
      }
      event.preventDefault();
      event.stopPropagation();
      try {
        const info = blobInfo.get(href);
        chrome.runtime.sendMessage(
          {
            type: "fdmx:download",
            url: href,
            referer: location.href,
            title: anchor.textContent?.trim() || document.title,
            filename: anchorFilename(anchor, href),
            filenameSource: anchor.hasAttribute("download") ? "anchor" : "url",
            mime: info?.mime || "",
          },
          () => void chrome.runtime.lastError,
        );
      } catch {
        // ignore
      }
    },
    false,
  );

  let timer = null;
  const observer = new MutationObserver(() => {
    if (timer) return;
    timer = setTimeout(() => {
      timer = null;
      report(collect());
    }, 1200);
  });
  try {
    observer.observe(document.documentElement, { childList: true, subtree: true });
  } catch {
    // documentElement may not exist at document_start
  }
})();
