// FDMX page scanner. Collects media elements and resource timing entries.
(() => {
  if (window.__fdmxContentLoaded) return;
  window.__fdmxContentLoaded = true;

  const STREAM_RE = /\.(m3u8|mpd)(\?|#|$)/i;
  const AUDIO_RE = /\.(mp3|m4a|aac|flac|ogg|opus|wav)(\?|#|$)/i;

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

    // Prefer streams when both a thumbnail and a stream point at the page.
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
    return undefined;
  });

  document.addEventListener(
    "click",
    (event) => {
      if (!event.altKey || event.button !== 0) return;
      const anchor = event.target?.closest?.("a[href]");
      if (!anchor) return;
      const href = anchor.href;
      if (!href || href.startsWith("javascript:") || href.startsWith("blob:")) return;
      event.preventDefault();
      event.stopPropagation();
      try {
        chrome.runtime.sendMessage({
          type: "fdmx:download",
          url: href,
          referer: location.href,
          title: anchor.textContent?.trim() || document.title,
        });
      } catch {
        // ignore
      }
    },
    true,
  );

  // Re-scan when navigating single-page apps or adding videos.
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


