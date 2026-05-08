const http = require("node:http");

const host = process.env.HOST || "127.0.0.1";
const port = Number(process.env.PORT || 3000);

const page = `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>DevBrowser Session Test</title>
    <style>
      :root {
        color-scheme: light dark;
        font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
        line-height: 1.4;
      }

      body {
        margin: 0;
        padding: 32px;
        background: Canvas;
        color: CanvasText;
      }

      main {
        width: min(920px, 100%);
        margin: 0 auto;
      }

      h1 {
        font-size: 24px;
        margin: 0 0 24px;
      }

      .toolbar {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;
        margin-bottom: 20px;
      }

      input,
      button {
        min-height: 36px;
        border: 1px solid color-mix(in srgb, CanvasText 28%, transparent);
        border-radius: 6px;
        background: Canvas;
        color: CanvasText;
        font: inherit;
      }

      input {
        min-width: 220px;
        padding: 0 10px;
      }

      button {
        cursor: pointer;
        padding: 0 12px;
      }

      section {
        border-top: 1px solid color-mix(in srgb, CanvasText 18%, transparent);
        padding: 16px 0;
      }

      pre {
        overflow: auto;
        padding: 12px;
        border-radius: 6px;
        background: color-mix(in srgb, CanvasText 8%, transparent);
      }
    </style>
  </head>
  <body>
    <main>
      <h1>DevBrowser Session Test</h1>

      <div class="toolbar">
        <input id="value" value="admin" aria-label="Session value" />
        <button id="save">Save value</button>
        <button id="refresh">Refresh readout</button>
        <button id="clear">Clear this session</button>
      </div>

      <section>
        <strong>Readout</strong>
        <pre id="readout">Loading...</pre>
      </section>
    </main>

    <script>
      const key = "devbrowser.session.value";
      const readout = document.querySelector("#readout");
      const valueInput = document.querySelector("#value");

      function openDb() {
        return new Promise((resolve, reject) => {
          const request = indexedDB.open("devbrowser-session-test", 1);
          request.onupgradeneeded = () => {
            request.result.createObjectStore("values");
          };
          request.onsuccess = () => resolve(request.result);
          request.onerror = () => reject(request.error);
        });
      }

      async function dbSet(value) {
        const db = await openDb();
        await new Promise((resolve, reject) => {
          const tx = db.transaction("values", "readwrite");
          tx.objectStore("values").put(value, key);
          tx.oncomplete = resolve;
          tx.onerror = () => reject(tx.error);
        });
        db.close();
      }

      async function dbGet() {
        const db = await openDb();
        const result = await new Promise((resolve, reject) => {
          const tx = db.transaction("values", "readonly");
          const request = tx.objectStore("values").get(key);
          request.onsuccess = () => resolve(request.result || null);
          request.onerror = () => reject(request.error);
        });
        db.close();
        return result;
      }

      async function cacheSet(value) {
        if (!("caches" in window)) return "unsupported";
        const cache = await caches.open("devbrowser-session-test");
        await cache.put("/session-test-cache-value", new Response(value));
        return "ok";
      }

      async function cacheGet() {
        if (!("caches" in window)) return "unsupported";
        const cache = await caches.open("devbrowser-session-test");
        const response = await cache.match("/session-test-cache-value");
        return response ? response.text() : null;
      }

      async function refreshReadout() {
        const data = {
          cookie: document.cookie || null,
          localStorage: localStorage.getItem(key),
          sessionStorage: sessionStorage.getItem(key),
          indexedDB: await dbGet(),
          cacheApi: await cacheGet(),
          userAgent: navigator.userAgent
        };

        readout.textContent = JSON.stringify(data, null, 2);
      }

      document.querySelector("#save").addEventListener("click", async () => {
        const value = valueInput.value;
        document.cookie = key + "=" + encodeURIComponent(value) + "; path=/; SameSite=Lax";
        localStorage.setItem(key, value);
        sessionStorage.setItem(key, value);
        await dbSet(value);
        await cacheSet(value);
        await refreshReadout();
      });

      document.querySelector("#refresh").addEventListener("click", refreshReadout);

      document.querySelector("#clear").addEventListener("click", async () => {
        document.cookie = key + "=; Max-Age=0; path=/; SameSite=Lax";
        localStorage.removeItem(key);
        sessionStorage.removeItem(key);
        await dbSet("");
        if ("caches" in window) {
          await caches.delete("devbrowser-session-test");
        }
        await refreshReadout();
      });

      refreshReadout();
    </script>
  </body>
</html>`;

const server = http.createServer((request, response) => {
  if (request.url === "/" || request.url === "/session-test") {
    response.writeHead(200, {
      "content-type": "text/html; charset=utf-8",
      "cache-control": "no-store",
    });
    response.end(page);
    return;
  }

  if (request.url === "/health") {
    response.writeHead(200, { "content-type": "application/json" });
    response.end(JSON.stringify({ ok: true }));
    return;
  }

  response.writeHead(404, { "content-type": "text/plain; charset=utf-8" });
  response.end("Not found");
});

server.listen(port, host, () => {
  console.log("Session test server listening on http://" + host + ":" + port + "/session-test");
});
