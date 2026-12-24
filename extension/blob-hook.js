(() => {
  if (window.__fdmxBlobHook) return;
  window.__fdmxBlobHook = true;
  const entries = new Map();
  const origCreate = URL.createObjectURL.bind(URL);
  const origRevoke = URL.revokeObjectURL.bind(URL);

  function post(payload) {
    try {
      window.postMessage({ source: "fdmx-blob-hook", ...payload }, "*");
    } catch {
      // ignore
    }
  }

  URL.createObjectURL = function (obj) {
    const url = origCreate(obj);
    try {
      if (obj instanceof Blob) {
        entries.set(url, { blob: obj, revoked: 0 });
        post({ type: "created", url, mime: obj.type || "", size: obj.size || 0 });
      }
    } catch {
      // ignore
    }
    return url;
  };

  URL.revokeObjectURL = function (url) {
    const entry = entries.get(url);
    if (!entry) {
      origRevoke(url);
      return;
    }
    entry.revoked = Date.now();
    setTimeout(() => {
      const current = entries.get(url);
      if (current && current.revoked) {
        entries.delete(url);
        origRevoke(url);
        post({ type: "released", url });
      }
    }, 90000);
  };

  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || data.source !== "fdmx-content") return;
    if (data.type === "hook-ping") {
      post({ type: "hook-ready" });
      return;
    }
    if (data.type === "get-blob") {
      const entry = entries.get(data.url);
      post({ type: "blob", requestId: data.requestId, blob: entry ? entry.blob : null });
      return;
    }
    if (data.type === "release") {
      const entry = entries.get(data.url);
      if (entry) {
        entry.revoked = Date.now();
        entries.delete(data.url);
        setTimeout(() => origRevoke(data.url), 1500);
        post({ type: "released", url: data.url });
      }
    }
  });
})();
