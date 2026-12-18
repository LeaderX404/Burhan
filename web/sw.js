// Explicit offline snapshots of Burhan-IDE's static build, never runtime data.
const scope = new URL(self.registration.scope);
const prefix = "burhan-ide:v1:" + scope.href + ":";
const metadataCache = prefix + "meta";
const pointerKey = new URL("./__burhan_ide_snapshot__", scope).href;
const shellKey = new URL("./index.html", scope).href;
const assetKinds = new Map([
  ["", "html"], ["index.html", "html"],
  ["ide.mjs", "js"], ["core.mjs", "js"], ["runner.mjs", "js"], ["sw.js", "js"], ["ide.css", "css"],
  ["qiyas.burhan", "text"], ["arud.burhan", "text"], ["muadalat.burhan", "text"],
  ["daftar.burhan", "text"], ["na7w.burhan", "text"],
]);
const binding = /^burhan(?:_logic_engine|_web)?-[0-9a-f]{8,64}\.js$/i;
const stylesheet = /^ide-[0-9a-f]{8,64}\.css$/i;
const wasm = /^burhan(?:_logic_engine|_web)?-[0-9a-f]{8,64}_bg\.wasm$/i;
const mime = {
  html: /^(?:text\/html|application\/xhtml\+xml)$/i,
  js: /^(?:text|application)\/(?:x-)?(?:java|ecma)script$/i,
  css: /^text\/css$/i,
  wasm: /^application\/wasm$/i,
  text: /^(?:text\/plain|application\/octet-stream)$/i,
};
let pending = Promise.resolve();

function scopedPath(url) {
  if (url.origin !== scope.origin || url.username || url.password ||
      url.search || url.hash || !url.pathname.startsWith(scope.pathname)) return null;
  return url.pathname.slice(scope.pathname.length);
}

function kind(name) {
  if (name === null) return null;
  if (binding.test(name)) return "js";
  if (stylesheet.test(name)) return "css";
  if (wasm.test(name)) return "wasm";
  return assetKinds.get(name) || null;
}

async function activeSnapshot() {
  // Do not initialize Cache Storage just because online navigation failed.
  const pointer = await caches.match(pointerKey, { cacheName: metadataCache });
  if (!pointer) return null;
  const snapshot = await pointer.json();
  if (typeof snapshot.current !== "string" || !snapshot.current.startsWith(prefix + "bundle:")) return null;
  return snapshot;
}

async function hasCompleteSnapshot(resources) {
  const active = await activeSnapshot();
  if (!active) return false;
  for (const [name, url] of resources) {
    const key = name === "index.html" ? shellKey : url.href;
    if (!await caches.match(key, { cacheName: active.current })) return false;
  }
  return true;
}

async function saveSnapshot(urls) {
  if (!Array.isArray(urls) || urls.length === 0 || urls.length > 32) {
    throw new Error("قائمة ملفات العمل دون اتصال غير صالحة.");
  }

  const resources = new Map();
  for (const url of urls) {
    if (typeof url !== "string" || url.length > 2048) {
      throw new Error("عنوان ملف العمل دون اتصال غير صالح.");
    }
    const parsed = new URL(url); // No base: incoming addresses must be absolute.
    const name = scopedPath(parsed);
    if (!kind(name)) throw new Error("لا يمكن حفظ ملف من خارج حزمة برهان.");
    resources.set(name, parsed);
  }

  const shell = resources.get("index.html") || resources.get("");
  const bindings = [...resources.keys()].filter(name => binding.test(name));
  const modules = [...resources.keys()].filter(name => wasm.test(name));
  const styles = [...resources.keys()].filter(name => kind(name) === "css");
  const required = [
    "ide.mjs", "core.mjs", "runner.mjs", "sw.js", "qiyas.burhan", "arud.burhan",
    "muadalat.burhan", "daftar.burhan", "na7w.burhan",
  ];
  if (!shell || bindings.length !== 1 || modules.length !== 1 || styles.length !== 1 ||
      !required.every(name => resources.has(name))) {
    throw new Error("حزمة برهان ناقصة؛ أعد تحميل الصفحة وحاول مرة أخرى.");
  }

  resources.delete("");
  resources.set("index.html", shell);
  const current = prefix + "bundle:" + crypto.randomUUID();
  const staged = await caches.open(current);
  let committed = false;
  try {
    // Omit credentials and do not follow redirects: do not save sign-in pages
    // or personalized responses. Treat a redirect as HTTP, not a network failure.
    const downloads = await Promise.allSettled([...resources].map(async ([name, url]) => {
      const response = await fetch(url.href, {
        cache: "reload", credentials: "omit", mode: "same-origin", redirect: "manual",
      }).catch(() => {
        const error = new Error("تعذّر تنزيل الملف الثابت: " + name);
        error.network = true;
        throw error;
      });
      const contentType = (response.headers.get("content-type") || "").split(";")[0].trim();
      if (!response.ok || !mime[kind(name)].test(contentType)) {
        throw new Error("تعذّر حفظ الملف الثابت: " + name);
      }
      if (name === "index.html") {
        const html = await response.clone().text();
        if (![bindings[0], modules[0], styles[0]].every(file => html.includes(file))) {
          throw new Error("تغيّرت ملفات التجميع؛ أعد تحميل الصفحة وحاول مرة أخرى.");
        }
      }
      await staged.put(name === "index.html" ? shellKey : url.href, response);
    }));
    const failed = downloads.filter(result => result.status === "rejected");
    if (failed.length) {
      // On an offline reload the UI requests the same manifest again. Do not
      // replace the active snapshot or report failure if it has every file.
      if (failed.every(result => result.reason?.network === true) &&
          await hasCompleteSnapshot(resources)) return;
      throw (failed.find(result => result.reason?.network !== true) || failed[0]).reason;
    }

    const previous = (await activeSnapshot())?.current;
    const meta = await caches.open(metadataCache);
    // A single pointer write commits the whole snapshot. Failed refreshes leave
    // the old pointer untouched, including across worker restarts.
    await meta.put(pointerKey, new Response(JSON.stringify({ current, previous })));
    committed = true;
    // Keep one older set of hashed assets for tabs opened before an update.
    try {
      for (const entry of await caches.keys()) {
        if (entry.startsWith(prefix + "bundle:") && entry !== current && entry !== previous) {
          await caches.delete(entry);
        }
      }
    } catch { /* Old inactive snapshots are harmless if deletion fails. */ }
  } finally {
    if (!committed) await caches.delete(current);
  }
}

self.addEventListener("install", event => event.waitUntil(self.skipWaiting()));
self.addEventListener("activate", event => event.waitUntil(self.clients.claim()));

self.addEventListener("message", event => {
  const port = event.ports[0];
  if (event.data?.type !== "CACHE_IDE" || !port) return;
  event.waitUntil(pending = pending.then(async () => {
    try {
      if (event.source?.type !== "window") {
        throw new Error("طلب حفظ غير مصرح به ضمن نطاق برهان.");
      }
      const source = new URL(event.source.url);
      source.search = "";
      source.hash = "";
      if (kind(scopedPath(source)) !== "html") {
        throw new Error("طلب حفظ غير مصرح به ضمن نطاق برهان.");
      }
      await saveSnapshot(event.data.urls);
      port.postMessage({ ok: true });
    } catch (error) {
      port.postMessage({
        ok: false,
        error: error instanceof Error ? error.message : "تعذّر الحفظ دون اتصال.",
      });
    } finally {
      port.close();
    }
  }).catch(() => {}));
});

self.addEventListener("fetch", event => {
  const request = event.request;
  if (request.method !== "GET" || request.headers.has("range")) return;
  const name = scopedPath(new URL(request.url));
  const navigation = request.mode === "navigate";
  if (!kind(name) || (navigation && kind(name) !== "html")) return;

  event.respondWith((async () => {
    try {
      // Success, redirects, and authorization failures are all returned verbatim.
      return await fetch(request);
    } catch (networkError) {
      const snapshot = await activeSnapshot();
      if (snapshot) {
        const key = kind(name) === "html" ? shellKey : request.url;
        const saved = await caches.match(key, { cacheName: snapshot.current });
        if (saved) return saved;
        if ((binding.test(name) || wasm.test(name)) &&
            snapshot.previous?.startsWith(prefix + "bundle:")) {
          const previous = await caches.match(key, { cacheName: snapshot.previous });
          if (previous) return previous;
        }
      }
      throw networkError;
    }
  })());
});
