import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const CHROME_CANDIDATES = [
  // macOS
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
  "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
  "/Applications/Chromium.app/Contents/MacOS/Chromium",
  // Windows
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  // Linux
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
];

const CHROME_PATH = CHROME_CANDIDATES.find((p) => fs.existsSync(p));
if (!CHROME_PATH) {
  throw new Error("Chrome/Chromium executable not found.");
}

const FFMPEG_CANDIDATES = [
  path.join(os.homedir(), ".local", "bin", "ffmpeg"),
  "/opt/homebrew/bin/ffmpeg",
  "/usr/local/bin/ffmpeg",
  "ffmpeg",
];
const FFMPEG_BIN =
  FFMPEG_CANDIDATES.find((p) => p === "ffmpeg" || fs.existsSync(p)) || "ffmpeg";

const OUT_DIR = path.resolve("docs", "assets");
const FRAMES_DIR = path.join(os.tmpdir(), `ai-arsenal-frames-${Date.now()}`);
const HERO_FRAMES_DIR = path.join(os.tmpdir(), `ai-arsenal-hero-${Date.now()}`);
const USER_DATA_DIR = path.join(os.tmpdir(), `ai-arsenal-chrome-${Date.now()}`);
fs.mkdirSync(OUT_DIR, { recursive: true });
fs.mkdirSync(FRAMES_DIR, { recursive: true });
fs.mkdirSync(HERO_FRAMES_DIR, { recursive: true });
fs.mkdirSync(USER_DATA_DIR, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function waitForHttp(url, timeoutMs = 15000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {}
    await sleep(250);
  }
  throw new Error(`Timed out waiting for ${url}`);
}

class CDPClient {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.nextId = 1;
    this.pending = new Map();
    this.ready = new Promise((resolve, reject) => {
      this.ws.addEventListener("open", resolve);
      this.ws.addEventListener("error", reject);
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data.toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(msg.error.message));
        else resolve(msg.result);
      }
    });
  }

  async send(method, params = {}) {
    await this.ready;
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async evalJS(expression) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    return res.result?.value;
  }

  async screenshot(filePath) {
    const res = await this.send("Page.captureScreenshot", { format: "png" });
    fs.writeFileSync(filePath, Buffer.from(res.data, "base64"));
  }

  async getCenter(selector) {
    const box = await this.evalJS(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    })()`);
    if (!box) throw new Error(`Selector not found: ${selector}`);
    return box;
  }

  async hoverSelector(selector) {
    const box = await this.getCenter(selector);
    await this.send("Input.dispatchMouseEvent", {
      type: "mouseMoved",
      x: box.x,
      y: box.y,
    });
    return box;
  }

  async clickSelector(selector) {
    const box = await this.hoverSelector(selector);
    await this.send("Input.dispatchMouseEvent", {
      type: "mousePressed",
      x: box.x,
      y: box.y,
      button: "left",
      clickCount: 1,
    });
    await this.send("Input.dispatchMouseEvent", {
      type: "mouseReleased",
      x: box.x,
      y: box.y,
      button: "left",
      clickCount: 1,
    });
  }

  async typeText(text) {
    for (const ch of text) {
      await this.send("Input.dispatchKeyEvent", {
        type: "keyDown",
        text: ch,
        key: ch,
      });
      await this.send("Input.dispatchKeyEvent", {
        type: "keyUp",
        key: ch,
      });
      await sleep(35);
    }
  }

  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

function buildAnimatedHeroHTML() {
  return `<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8" />
<style>
  * { box-sizing: border-box; margin: 0; padding: 0; }
  body {
    width: 1000px;
    height: 280px;
    overflow: hidden;
    background: #05070e;
    font-family: "Segoe UI Variable", -apple-system, BlinkMacSystemFont, "SF Pro Display", "Ubuntu Sans", system-ui, sans-serif;
    color: #f8fafc;
    -webkit-font-smoothing: antialiased;
  }
  .hero {
    position: relative;
    width: 1000px;
    height: 280px;
    border-radius: 18px;
    overflow: hidden;
    background:
      radial-gradient(ellipse 62% 85% at 48% -12%, rgba(16, 185, 129, 0.28), rgba(6, 182, 212, 0.12) 45%, transparent 78%),
      radial-gradient(circle at 88% 82%, rgba(236, 72, 153, 0.22), transparent 40%),
      radial-gradient(circle at 10% 50%, rgba(56, 189, 248, 0.2), transparent 36%),
      linear-gradient(135deg, #050811 0%, #0d1428 48%, #120822 100%);
    border: 1.5px solid rgba(255, 255, 255, 0.14);
    display: flex;
    align-items: center;
    padding: 0 32px;
    gap: 26px;
  }
  .grid-bg {
    position: absolute;
    inset: 0;
    background-image:
      linear-gradient(rgba(255,255,255,0.032) 1px, transparent 1px),
      linear-gradient(90deg, rgba(255,255,255,0.032) 1px, transparent 1px);
    background-size: 28px 28px;
  }
  .scanline {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 200px;
    background: linear-gradient(90deg, transparent, rgba(56, 189, 248, 0.08), rgba(236, 72, 153, 0.09), transparent);
    pointer-events: none;
  }
  .top-line, .bot-line {
    position: absolute;
    left: 34px;
    right: 34px;
    height: 2px;
    border-radius: 2px;
    background: linear-gradient(90deg, transparent, #10b981 20%, #06b6d4 48%, #ec4899 76%, transparent);
    opacity: 0.9;
  }
  .top-line { top: 1px; }
  .bot-line { bottom: 1px; opacity: 0.72; }

  .emblem {
    position: relative;
    z-index: 2;
    width: 128px;
    height: 128px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
  }
  .emblem svg { overflow: visible; }
  .emblem-center {
    position: absolute;
    text-align: center;
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
  }
  .emblem-num {
    font-size: 33px;
    font-weight: 800;
    line-height: 1;
    color: #ffffff;
  }
  .emblem-sub {
    font-size: 8.5px;
    font-weight: 800;
    letter-spacing: 0.16em;
    color: #6ee7b7;
    margin-top: 4px;
  }

  .copy {
    position: relative;
    z-index: 2;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .eyebrow-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .eyebrow {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 10px;
    border-radius: 99px;
    background: rgba(16, 185, 129, 0.14);
    border: 1px solid rgba(16, 185, 129, 0.38);
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: #6ee7b7;
  }
  .vibe-chip {
    display: inline-flex;
    align-items: center;
    padding: 4px 8px;
    border-radius: 99px;
    background: rgba(236, 72, 153, 0.18);
    border: 1px solid rgba(236, 72, 153, 0.48);
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 9px;
    font-weight: 800;
    letter-spacing: 0.1em;
    color: #f9a8d4;
  }
  .live-dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #10b981;
  }
  h1 {
    font-size: 46px;
    font-weight: 800;
    letter-spacing: 0.11em;
    line-height: 1;
    background: linear-gradient(90deg, #ffffff 0%, #a7f3d0 42%, #67e8f9 72%, #f472b6 100%);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
  }
  .sub {
    font-size: 13px;
    color: #cbd5e1;
    font-weight: 500;
  }
  .pills {
    display: flex;
    gap: 7px;
    flex-wrap: wrap;
    margin-top: 1px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px;
    border-radius: 7px;
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 9.5px;
    font-weight: 700;
    border: 1px solid;
  }
  .pill i { width: 6px; height: 6px; border-radius: 50%; display: block; }
  .p-em { background: rgba(16,185,129,0.14); border-color: rgba(16,185,129,0.42); color: #d1fae5; }
  .p-em i { background: #10b981; }
  .p-cy { background: rgba(6,182,212,0.14); border-color: rgba(6,182,212,0.42); color: #cffafe; }
  .p-cy i { background: #06b6d4; }
  .p-am { background: rgba(245,158,11,0.14); border-color: rgba(245,158,11,0.42); color: #fef3c7; }
  .p-am i { background: #f59e0b; }
  .p-pk { background: rgba(236,72,153,0.15); border-color: rgba(236,72,153,0.45); color: #fce7f3; }
  .p-pk i { background: #ec4899; }

  .specs {
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 9px;
    font-weight: 600;
    color: #7c8ea8;
    letter-spacing: 0.06em;
  }

  .hud-card {
    position: relative;
    z-index: 2;
    width: 238px;
    padding: 13px 14px;
    border-radius: 13px;
    background: rgba(14, 20, 38, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.14);
    box-shadow: 0 12px 34px rgba(0, 0, 0, 0.5), inset 0 1px 0 rgba(255, 255, 255, 0.14);
    display: flex;
    flex-direction: column;
    gap: 8.5px;
    flex-shrink: 0;
  }
  .hud-head {
    display: flex;
    justify-content: space-between;
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 8.5px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: #64748b;
  }
  .hud-head span:last-child { color: #38bdf8; }
  .bar-row { display: flex; flex-direction: column; gap: 3.5px; }
  .bar-meta {
    display: flex;
    justify-content: space-between;
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 9.5px;
    color: #cbd5e1;
  }
  .bar-track {
    display: grid;
    grid-template-columns: repeat(14, 1fr);
    gap: 2.5px;
    height: 6.5px;
  }
  .seg {
    border-radius: 2px;
    background: rgba(255,255,255,0.08);
  }
  .advisor-mini {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 5px 8px;
    border-radius: 7px;
    background: linear-gradient(90deg, rgba(245, 158, 11, 0.18), rgba(236, 72, 153, 0.12));
    border: 1px solid rgba(245, 158, 11, 0.42);
    font-family: "Cascadia Mono", "SF Mono", Consolas, "Ubuntu Sans Mono", monospace;
    font-size: 8.5px;
    font-weight: 700;
    color: #fde68a;
  }
</style>
</head>
<body>
  <div class="hero">
    <div class="grid-bg"></div>
    <div id="scan" class="scanline"></div>
    <div class="top-line"></div>
    <div class="bot-line"></div>

    <div class="emblem">
      <svg width="128" height="128" viewBox="0 0 128 128">
        <defs>
          <linearGradient id="ringGrad" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0%" stop-color="#10b981"/>
            <stop offset="55%" stop-color="#22d3ee"/>
            <stop offset="100%" stop-color="#ec4899"/>
          </linearGradient>
        </defs>
        <circle cx="64" cy="64" r="54" fill="#090e1c" stroke="#1e293b" stroke-width="9"/>
        <circle id="ring" cx="64" cy="64" r="54" fill="none" stroke="url(#ringGrad)" stroke-width="9" stroke-linecap="round" stroke-dasharray="285 339.3" transform="rotate(-90 64 64)"/>
        <circle id="orbit" cx="64" cy="64" r="40" fill="none" stroke="#ec4899" stroke-opacity="0.45" stroke-width="1.5" stroke-dasharray="4 6"/>
      </svg>
      <div class="emblem-center">
        <div id="pctNum" class="emblem-num">84</div>
        <div class="emblem-sub">LOCKED IN</div>
      </div>
    </div>

    <div class="copy">
      <div class="eyebrow-row">
        <span class="eyebrow">
          <span id="liveDot" class="live-dot"></span>
          <span>WINDOWS 11 ACRYLIC · MACOS MENU BAR</span>
        </span>
        <span class="vibe-chip">CTRL+K · MINI HUD</span>
      </div>
      <h1>AI ARSENAL</h1>
      <div class="sub">Mission-control HUD for Antigravity, Codex, Claude Code &amp; your AI Credit Vault.</div>
      <div class="pills">
        <span class="pill p-em"><i></i>ANTIGRAVITY</span>
        <span class="pill p-cy"><i></i>CODEX · CLAUDE</span>
        <span class="pill p-am"><i></i>FLOW · HIGGSFIELD</span>
        <span class="pill p-pk"><i></i>API VAULT · CYBER</span>
      </div>
      <div class="specs">RUST + TAURI V2 · LIVE DEEPSEEK/OPENROUTER SYNC · 72H CREDIT ALERTS · 5 THEMES</div>
    </div>

    <div class="hud-card">
      <div class="hud-head"><span>FLEET + VAULT HUD</span><span>LIVE</span></div>
      <div class="bar-row">
        <div class="bar-meta"><span>AGY · 5h</span><strong id="v1" style="color:#10b981">84%</strong></div>
        <div id="b1" class="bar-track"></div>
      </div>
      <div class="bar-row">
        <div class="bar-meta"><span>Codex · Wk</span><strong id="v2" style="color:#06b6d4">55%</strong></div>
        <div id="b2" class="bar-track"></div>
      </div>
      <div class="bar-row">
        <div class="bar-meta"><span>Google Flow</span><strong id="v3" style="color:#38bdf8">680 cr</strong></div>
        <div id="b3" class="bar-track"></div>
      </div>
      <div class="bar-row">
        <div class="bar-meta"><span>Higgsfield AI</span><strong id="v4" style="color:#f43f5e">420 cr</strong></div>
        <div id="b4" class="bar-track"></div>
      </div>
      <div id="adv" class="advisor-mini">
        <span>BURN FIRST · FLOW 11h</span>
        <span>⚡</span>
      </div>
    </div>
  </div>
  <script>
    function renderBar(id, count, color, phase) {
      const el = document.getElementById(id);
      let html = "";
      for (let i = 0; i < 14; i++) {
        const lit = i < count;
        const glow = lit && i === count - 1 ? "box-shadow:0 0 8px " + color + ";filter:brightness(1.25);" : "";
        const op = lit ? (0.5 + 0.5 * ((i + 1) / 14) + 0.06 * Math.sin(phase + i * 0.5)).toFixed(2) : "1";
        html += '<span class="seg" style="' + (lit ? 'background:' + color + ';opacity:' + op + ';' + glow : '') + '"></span>';
      }
      el.innerHTML = html;
    }
    window.setHeroFrame = (t) => {
      const angle = t * Math.PI * 2;
      const scanX = -220 + t * 1420;
      document.getElementById("scan").style.transform = "translateX(" + scanX.toFixed(1) + "px)";
      const orbitDeg = (t * 360).toFixed(1);
      document.getElementById("orbit").setAttribute("transform", "rotate(" + orbitDeg + " 64 64)");
      const pulse = 0.55 + 0.45 * Math.sin(angle * 2);
      document.getElementById("liveDot").style.boxShadow = "0 0 " + (6 + pulse * 10).toFixed(1) + "px #10b981";

      const p1 = Math.round(84 + Math.sin(angle) * 2);
      const p2 = Math.round(55 + Math.cos(angle) * 3);
      const p3 = Math.round(68 + Math.sin(angle + 1.2) * 3);
      const p4 = Math.round(70 + Math.cos(angle + 0.8) * 3);
      document.getElementById("pctNum").textContent = String(p1);
      document.getElementById("v1").textContent = p1 + "%";
      document.getElementById("v2").textContent = p2 + "%";
      document.getElementById("v3").textContent = (p3 * 10) + " cr";
      document.getElementById("v4").textContent = (p4 * 6) + " cr";

      const circ = 339.292;
      const dash = ((p1 / 100) * circ).toFixed(1);
      document.getElementById("ring").setAttribute("stroke-dasharray", dash + " " + circ.toFixed(1));

      renderBar("b1", Math.round((p1 / 100) * 14), "#10b981", angle);
      renderBar("b2", Math.round((p2 / 100) * 14), "#06b6d4", angle + 1);
      renderBar("b3", Math.round((p3 / 100) * 14), "#38bdf8", angle + 2);
      renderBar("b4", Math.round((p4 / 100) * 14), "#f43f5e", angle + 3);
    };
    window.setHeroFrame(0);
  </script>
</body>
</html>`;
}

function startStaticDistServer(distDir) {
  const mimeTypes = {
    ".html": "text/html; charset=utf-8",
    ".js": "application/javascript; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".json": "application/json",
  };
  return new Promise((resolve, reject) => {
    const server = http.createServer((req, res) => {
      const urlPath = (req.url || "/").split("?")[0];
      if (urlPath === "/__hero__.html") {
        res.writeHead(200, { "Content-Type": "text/html; charset=utf-8" });
        res.end(buildAnimatedHeroHTML());
        return;
      }
      const rel = urlPath === "/" ? "index.html" : urlPath.replace(/^\/+/, "");
      const filePath = path.join(distDir, rel);
      if (!fs.existsSync(filePath) || fs.statSync(filePath).isDirectory()) {
        res.writeHead(404);
        res.end("Not found");
        return;
      }
      const ext = path.extname(filePath);
      res.writeHead(200, {
        "Content-Type": mimeTypes[ext] || "application/octet-stream",
      });
      fs.createReadStream(filePath).pipe(res);
    });
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const addr = server.address();
      resolve({ server, port: addr.port });
    });
  });
}

function encodeGif(framePattern, fps, outPath) {
  const palettePath = path.join(path.dirname(framePattern), "palette.png");
  execFileSync(
    FFMPEG_BIN,
    [
      "-y",
      "-framerate",
      String(fps),
      "-i",
      framePattern,
      "-vf",
      "palettegen=max_colors=256:stats_mode=diff",
      palettePath,
    ],
    { stdio: "ignore" },
  );
  execFileSync(
    FFMPEG_BIN,
    [
      "-y",
      "-framerate",
      String(fps),
      "-i",
      framePattern,
      "-i",
      palettePath,
      "-lavfi",
      "paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle",
      "-loop",
      "0",
      outPath,
    ],
    { stdio: "ignore" },
  );
}

/** Expands the focused provider's weekly limit and shows its last 7 days. */
async function openWeeklyHistory(cdp) {
  const scrollTo = (selector) =>
    cdp.evalJS(
      `document.querySelector(${JSON.stringify(selector)}).scrollIntoView({ block: "center" })`,
    );
  await scrollTo(".bucket-card:last-child");
  await sleep(120);
  await cdp.clickSelector(".bucket-card:last-child .bento-head");
  await sleep(260);
  await scrollTo(".bucket-history");
  await sleep(120);
  await cdp.clickSelector(".history-chip:last-child");
  await sleep(260);
}

async function run() {
  execFileSync(
    process.platform === "win32" ? "cmd.exe" : "npm",
    process.platform === "win32"
      ? ["/c", "npm", "run", "build"]
      : ["run", "build"],
    { stdio: "ignore" },
  );
  const { server, port } = await startStaticDistServer(path.resolve("dist"));
  const BASE_URL = `http://127.0.0.1:${port}`;

  let chrome = null;
  let cdp = null;

  try {
    const debugPort = 9337;
    chrome = spawn(
      CHROME_PATH,
      [
        "--headless=new",
        `--remote-debugging-port=${debugPort}`,
        `--user-data-dir=${USER_DATA_DIR}`,
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--window-size=1000,660",
        "about:blank",
      ],
      { stdio: "ignore", windowsHide: true },
    );

    await waitForHttp(`http://127.0.0.1:${debugPort}/json/version`);
    const targets = await fetch(`http://127.0.0.1:${debugPort}/json`).then((r) =>
      r.json(),
    );
    const pageTarget = targets.find((t) => t.type === "page");
    if (!pageTarget) throw new Error("No Chrome page target found");

    cdp = new CDPClient(pageTarget.webSocketDebuggerUrl);
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    const setViewport = async (width, height, scale) => {
      await cdp.send("Emulation.setDeviceMetricsOverride", {
        width,
        height,
        deviceScaleFactor: scale,
        mobile: false,
      });
    };

    const navigate = async (url) => {
      await cdp.send("Page.navigate", { url });
      await sleep(750);
    };

    // === A. ANIMATED HERO BANNER GIF + 2x STATIC HERO PNG ===
    await setViewport(1000, 280, 2);
    await navigate(`${BASE_URL}/__hero__.html`);
    await cdp.evalJS("window.setHeroFrame(0.30)");
    await sleep(40);
    await cdp.screenshot(path.join(OUT_DIR, "hero-banner.png"));

    await setViewport(1000, 280, 1);
    const heroFrames = 36;
    for (let i = 0; i < heroFrames; i++) {
      await cdp.evalJS(`window.setHeroFrame(${(i / heroFrames).toFixed(4)})`);
      await cdp.screenshot(
        path.join(HERO_FRAMES_DIR, `hero_${String(i).padStart(4, "0")}.png`),
      );
    }
    encodeGif(
      path.join(HERO_FRAMES_DIR, "hero_%04d.png"),
      15,
      path.join(OUT_DIR, "hero-banner.gif"),
    );

    // === B. HIGH-RES 2x RETINA STATIC SCREENSHOTS ===
    await setViewport(440, 660, 2);

    // 1. Live Quota Bento HUD + Fleet Vibe + Tactical Advisor + Reset Horizon + Vault Glance
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=obsidian`);
    await cdp.screenshot(path.join(OUT_DIR, "screen-live-quota.png"));

    // 2. Claude Code Focused (Live Hovered 7-Day Activity Inspector + Predictive Sparkline)
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(260);
    await cdp.hoverSelector(".activity-bars-grid .activity-bar-col:nth-child(5)");
    await sleep(160);
    await cdp.screenshot(path.join(OUT_DIR, "screen-claude-activity.png"));

    // 3. AI Credit Vault — Google Flow, Higgsfield AI, Claude/OpenAI API Balances + Smart Chips + Brand Icons
    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=cyber`);
    await cdp.hoverSelector(".manual-card:first-of-type");
    await sleep(220);
    await cdp.screenshot(path.join(OUT_DIR, "screen-manual-slidebar.png"));

    // 4. Command Palette (Ctrl+K) floating over Cyber theme
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=cyber`);
    await cdp.clickSelector(".top-actions .chrome-btn:first-child");
    await sleep(240);
    await cdp.screenshot(path.join(OUT_DIR, "screen-command-palette.png"));

    // 4b. Quick logging: a typed command shows the resulting balance before saving
    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=obsidian`);
    await cdp.clickSelector(".top-actions .chrome-btn:first-child");
    await sleep(240);
    await cdp.typeText("flow -100");
    await sleep(200);
    await cdp.screenshot(path.join(OUT_DIR, "screen-quick-log.png"));

    // 4c. Expanded weekly limit with its 7-day history
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=midnight`);
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(260);
    await openWeeklyHistory(cdp);
    await cdp.screenshot(path.join(OUT_DIR, "screen-usage-history.png"));

    // 5. Settings Studio — CLIs & Data (Live CLI Detection + DeepSeek/OpenRouter Live API Sync)
    await navigate(`${BASE_URL}/?demo=1&tab=settings&theme=obsidian`);
    await cdp.clickSelector(".settings-subnav button.settings-subtab:nth-of-type(3)");
    await sleep(260);
    await cdp.screenshot(path.join(OUT_DIR, "screen-settings-studio.png"));

    // 6. 5-Theme Lineup (Obsidian · Cyber · Midnight · Frosted Glass · Light)
    const tmpCyber = path.join(FRAMES_DIR, "q-cyber.png");
    const tmpMidnight = path.join(FRAMES_DIR, "q-midnight.png");
    const tmpGlass = path.join(FRAMES_DIR, "q-glass.png");
    const tmpLight = path.join(FRAMES_DIR, "q-light.png");

    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=cyber`);
    await cdp.screenshot(tmpCyber);

    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=midnight`);
    await cdp.screenshot(tmpMidnight);

    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=glass`);
    await cdp.evalJS(`(() => {
      document.documentElement.classList.add("is-macos");
      document.body.style.background =
        "radial-gradient(circle at 20% 20%, #0ea5e9 0%, #312e81 42%, #0f172a 100%)";
      document.body.style.padding = "10px";
    })()`);
    await sleep(160);
    await cdp.screenshot(tmpGlass);

    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=light`);
    await cdp.screenshot(tmpLight);

    execFileSync(
      FFMPEG_BIN,
      [
        "-y",
        "-i",
        path.join(OUT_DIR, "screen-live-quota.png"),
        "-i",
        tmpCyber,
        "-i",
        tmpMidnight,
        "-i",
        tmpGlass,
        "-i",
        tmpLight,
        "-filter_complex",
        "[0:v]scale=280:-1,pad=292:436:6:6:color=#05070e[a];" +
          "[1:v]scale=280:-1,pad=292:436:6:6:color=#05070e[b];" +
          "[2:v]scale=280:-1,pad=292:436:6:6:color=#05070e[c];" +
          "[3:v]scale=280:-1,pad=292:436:6:6:color=#05070e[d];" +
          "[4:v]scale=280:-1,pad=292:436:6:6:color=#05070e[e];" +
          "[a][b][c][d][e]hstack=inputs=5,pad=iw+20:ih+20:10:10:color=#05070e",
        path.join(OUT_DIR, "screen-themes-trio.png"),
      ],
      { stdio: "ignore" },
    );

    // === C. REAL INTERACTIVE MOTION GIF (1x crisp 440x660) ===
    await setViewport(440, 660, 1);
    let frameIdx = 0;
    const snap = async (repeat = 1) => {
      const firstPath = path.join(
        FRAMES_DIR,
        `frame_${String(frameIdx).padStart(4, "0")}.png`,
      );
      await cdp.screenshot(firstPath);
      frameIdx++;
      for (let i = 1; i < repeat; i++) {
        const copyPath = path.join(
          FRAMES_DIR,
          `frame_${String(frameIdx).padStart(4, "0")}.png`,
        );
        fs.copyFileSync(firstPath, copyPath);
        frameIdx++;
      }
    };

    // Scene 1: Live Bento HUD + Reset Horizon hover + Vault Glance
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=obsidian`);
    await snap(8);
    const horizonCount = await cdp.evalJS(
      `document.querySelectorAll(".horizon-node").length`,
    );
    for (let i = 1; i <= Math.min(horizonCount || 0, 4); i++) {
      await cdp.hoverSelector(`.horizon-node:nth-of-type(${i})`);
      await sleep(100);
      await snap(3);
    }

    // Scene 2: Focus Claude Code & inspect 7-Day Activity bars
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(220);
    await snap(4);
    for (const dayIdx of [2, 5, 7]) {
      await cdp.hoverSelector(
        `.activity-bars-grid .activity-bar-col:nth-child(${dayIdx})`,
      );
      await sleep(90);
      await snap(3);
    }

    // Scene 2b: Expand the weekly limit and scrub its 7-day history
    await openWeeklyHistory(cdp);
    await snap(6);
    const chart = await cdp.evalJS(`(() => {
      const r = document.querySelector(".bucket-history svg").getBoundingClientRect();
      return { left: r.left, width: r.width, cy: r.top + r.height / 2 };
    })()`);
    for (const ratio of [0.2, 0.45, 0.62, 0.85]) {
      await cdp.send("Input.dispatchMouseEvent", {
        type: "mouseMoved",
        x: chart.left + chart.width * ratio,
        y: chart.cy,
      });
      await sleep(70);
      await snap(3);
    }

    // Scene 3: Slide into AI Credit Vault -> Google Flow / Higgsfield AI -> LIVE Plasma Slidebar drag!
    await cdp.clickSelector(".nav-tabs button.nav-tab:nth-of-type(2)");
    await sleep(280);
    await snap(7);

    const railBox = await cdp.evalJS(`(() => {
      const el = document.querySelector(".manual-card:first-of-type .sb-rail-wrap");
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { left: r.left, width: r.width, cy: r.top + r.height / 2 };
    })()`);

    if (railBox) {
      const startX = railBox.left + railBox.width * 0.68;
      await cdp.send("Input.dispatchMouseEvent", {
        type: "mouseMoved",
        x: startX,
        y: railBox.cy,
      });
      await cdp.send("Input.dispatchMouseEvent", {
        type: "mousePressed",
        x: startX,
        y: railBox.cy,
        button: "left",
        clickCount: 1,
      });
      await sleep(50);
      await snap(2);

      // Sweep into crimson <20% warning
      for (const ratio of [0.56, 0.42, 0.28, 0.14]) {
        const x = railBox.left + railBox.width * ratio;
        await cdp.send("Input.dispatchMouseEvent", {
          type: "mouseMoved",
          x,
          y: railBox.cy,
          buttons: 1,
        });
        await sleep(50);
        await snap(2);
      }
      await snap(4);

      // Sweep smoothly back up to 80%
      for (const ratio of [0.34, 0.58, 0.80]) {
        const x = railBox.left + railBox.width * ratio;
        await cdp.send("Input.dispatchMouseEvent", {
          type: "mouseMoved",
          x,
          y: railBox.cy,
          buttons: 1,
        });
        await sleep(50);
        await snap(2);
      }

      await cdp.send("Input.dispatchMouseEvent", {
        type: "mouseReleased",
        x: railBox.left + railBox.width * 0.80,
        y: railBox.cy,
        button: "left",
        clickCount: 1,
      });
      await sleep(100);
      await snap(4);
    }

    // Scene 3b: Log spend by typing it
    await cdp.clickSelector(".top-actions .chrome-btn:first-child");
    await sleep(220);
    for (const ch of "flow -100") {
      await cdp.typeText(ch);
      await snap(1);
    }
    await sleep(120);
    await snap(7);
    await cdp.clickSelector(".palette-item.is-active");
    await sleep(260);
    await snap(9);

    // Scene 4: Open Command Palette (Ctrl+K) -> type "cyber" -> switch to Cyber neon theme!
    await cdp.clickSelector(".top-actions .chrome-btn:first-child");
    await sleep(220);
    await snap(6);
    await cdp.typeText("cyber");
    await sleep(160);
    await snap(6);
    await cdp.clickSelector(".palette-item.is-active");
    await sleep(260);
    await snap(8);

    // Scene 5: Settings Studio -> Acoustic Visualizer -> Theme Skin Live Morph (Glass -> Light -> Obsidian)
    await cdp.clickSelector(".nav-tabs button.nav-tab:nth-of-type(3)");
    await sleep(260);
    await snap(5);

    await cdp.clickSelector(".settings-subnav button.settings-subtab:nth-of-type(2)"); // Alerts & Sound
    await sleep(240);
    await cdp.clickSelector(".notif-test-grid .secondary-btn:first-child");
    for (let i = 0; i < 6; i++) {
      await sleep(90);
      await snap(1);
    }

    await cdp.clickSelector(".settings-subnav button.settings-subtab:nth-of-type(1)"); // General -> Theme Skins
    await sleep(240);
    await snap(4);
    await cdp.clickSelector(".theme-swatch-grid .theme-skin-btn:nth-of-type(3)"); // Glass
    await sleep(200);
    await snap(6);
    await cdp.clickSelector(".theme-swatch-grid .theme-skin-btn:nth-of-type(5)"); // Light
    await sleep(200);
    await snap(6);
    await cdp.clickSelector(".theme-swatch-grid .theme-skin-btn:nth-of-type(1)"); // Obsidian
    await sleep(200);
    await snap(4);

    const gifPath = path.join(OUT_DIR, "ai-arsenal-motion.gif");
    encodeGif(path.join(FRAMES_DIR, "frame_%04d.png"), 10, gifPath);

    console.log(
      `Hero GIF: ${(fs.statSync(path.join(OUT_DIR, "hero-banner.gif")).size / 1024).toFixed(1)} KB`,
    );
    console.log(
      `Motion GIF: ${frameIdx} frames -> ${(fs.statSync(gifPath).size / 1024).toFixed(1)} KB`,
    );
  } finally {
    cdp?.close();
    try {
      chrome?.kill("SIGKILL");
    } catch {}
    try {
      server.close();
    } catch {}
    await sleep(300);
    for (const dir of [FRAMES_DIR, HERO_FRAMES_DIR, USER_DATA_DIR]) {
      try {
        fs.rmSync(dir, {
          recursive: true,
          force: true,
          maxRetries: 4,
          retryDelay: 200,
        });
      } catch {}
    }
  }
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
