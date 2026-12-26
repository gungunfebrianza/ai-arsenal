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
    height: 270px;
    overflow: hidden;
    background: #06090f;
    font-family: -apple-system, BlinkMacSystemFont, "SF Pro Display", "Segoe UI", system-ui, sans-serif;
    color: #f8fafc;
    -webkit-font-smoothing: antialiased;
  }
  .hero {
    position: relative;
    width: 1000px;
    height: 270px;
    border-radius: 18px;
    overflow: hidden;
    background:
      radial-gradient(ellipse 65% 85% at 50% -10%, rgba(16, 185, 129, 0.28), rgba(6, 182, 212, 0.10) 48%, transparent 78%),
      radial-gradient(circle at 11% 50%, rgba(16, 185, 129, 0.22), transparent 34%),
      linear-gradient(135deg, #060a12 0%, #0d1629 50%, #070b15 100%);
    border: 1.5px solid rgba(255, 255, 255, 0.12);
    display: flex;
    align-items: center;
    padding: 0 34px;
    gap: 28px;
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
    width: 180px;
    background: linear-gradient(90deg, transparent, rgba(16, 185, 129, 0.085), rgba(6, 182, 212, 0.06), transparent);
    pointer-events: none;
  }
  .top-line, .bot-line {
    position: absolute;
    left: 36px;
    right: 36px;
    height: 2px;
    border-radius: 2px;
    background: linear-gradient(90deg, transparent, #10b981 24%, #06b6d4 54%, #f59e0b 80%, transparent);
    opacity: 0.85;
  }
  .top-line { top: 1px; }
  .bot-line { bottom: 1px; opacity: 0.68; }

  .emblem {
    position: relative;
    z-index: 2;
    width: 126px;
    height: 126px;
    flex-shrink: 0;
    display: grid;
    place-items: center;
  }
  .emblem svg { overflow: visible; }
  .emblem-center {
    position: absolute;
    text-align: center;
    font-family: "SF Mono", Menlo, Consolas, monospace;
  }
  .emblem-num {
    font-size: 32px;
    font-weight: 800;
    line-height: 1;
    color: #ffffff;
  }
  .emblem-sub {
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.16em;
    color: #6ee7b7;
    margin-top: 3px;
  }

  .copy {
    position: relative;
    z-index: 2;
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .eyebrow {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    align-self: flex-start;
    padding: 4px 11px;
    border-radius: 99px;
    background: rgba(16, 185, 129, 0.14);
    border: 1px solid rgba(16, 185, 129, 0.38);
    font-family: "SF Mono", Menlo, Consolas, monospace;
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: #6ee7b7;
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
    background: linear-gradient(90deg, #ffffff 0%, #a7f3d0 55%, #67e8f9 100%);
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
  }
  .sub {
    font-size: 13.5px;
    color: #94a3b8;
    font-weight: 500;
  }
  .pills {
    display: flex;
    gap: 8px;
    margin-top: 2px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    border-radius: 8px;
    font-family: "SF Mono", Menlo, Consolas, monospace;
    font-size: 10px;
    font-weight: 700;
    border: 1px solid;
  }
  .pill i { width: 6px; height: 6px; border-radius: 50%; display: block; }
  .p-em { background: rgba(16,185,129,0.14); border-color: rgba(16,185,129,0.4); color: #d1fae5; }
  .p-em i { background: #10b981; }
  .p-cy { background: rgba(6,182,212,0.14); border-color: rgba(6,182,212,0.4); color: #cffafe; }
  .p-cy i { background: #06b6d4; }
  .p-am { background: rgba(245,158,11,0.14); border-color: rgba(245,158,11,0.4); color: #fef3c7; }
  .p-am i { background: #f59e0b; }
  .p-vi { background: rgba(139,92,246,0.14); border-color: rgba(139,92,246,0.4); color: #ede9fe; }
  .p-vi i { background: #a78bfa; }

  .specs {
    font-family: "SF Mono", Menlo, Consolas, monospace;
    font-size: 9.5px;
    font-weight: 600;
    color: #64748b;
    letter-spacing: 0.06em;
  }

  .hud-card {
    position: relative;
    z-index: 2;
    width: 222px;
    padding: 13px 14px;
    border-radius: 13px;
    background: rgba(14, 21, 38, 0.92);
    border: 1px solid rgba(255, 255, 255, 0.13);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45), inset 0 1px 0 rgba(255, 255, 255, 0.12);
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex-shrink: 0;
  }
  .hud-head {
    display: flex;
    justify-content: space-between;
    font-family: "SF Mono", Menlo, Consolas, monospace;
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.1em;
    color: #64748b;
  }
  .hud-head span:last-child { color: #10b981; }
  .bar-row { display: flex; flex-direction: column; gap: 4px; }
  .bar-meta {
    display: flex;
    justify-content: space-between;
    font-family: "SF Mono", Menlo, Consolas, monospace;
    font-size: 10px;
    color: #cbd5e1;
  }
  .bar-track {
    display: grid;
    grid-template-columns: repeat(14, 1fr);
    gap: 2.5px;
    height: 7px;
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
    background: rgba(16, 185, 129, 0.12);
    border: 1px solid rgba(16, 185, 129, 0.34);
    font-family: "SF Mono", Menlo, Consolas, monospace;
    font-size: 8.5px;
    font-weight: 700;
    color: #6ee7b7;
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
      <svg width="126" height="126" viewBox="0 0 126 126">
        <circle cx="63" cy="63" r="54" fill="#0a0f1c" stroke="#1e293b" stroke-width="9"/>
        <circle id="ring" cx="63" cy="63" r="54" fill="none" stroke="#10b981" stroke-width="9" stroke-linecap="round" stroke-dasharray="285 339.3" transform="rotate(-90 63 63)"/>
        <circle id="orbit" cx="63" cy="63" r="40" fill="none" stroke="#06b6d4" stroke-opacity="0.4" stroke-width="1.5" stroke-dasharray="4 6"/>
      </svg>
      <div class="emblem-center">
        <div id="pctNum" class="emblem-num">84</div>
        <div class="emblem-sub">LIVE %</div>
      </div>
    </div>

    <div class="copy">
      <div class="eyebrow">
        <span id="liveDot" class="live-dot"></span>
        <span>MACOS MENU BAR · WINDOWS TRAY HUD</span>
      </div>
      <h1>AI ARSENAL</h1>
      <div class="sub">Mission-control HUD for Antigravity, OpenAI Codex, Claude Code &amp; custom AI pools.</div>
      <div class="pills">
        <span class="pill p-em"><i></i>ANTIGRAVITY</span>
        <span class="pill p-cy"><i></i>OPENAI CODEX</span>
        <span class="pill p-am"><i></i>CLAUDE CODE</span>
        <span class="pill p-vi"><i></i>FROSTED GLASS</span>
      </div>
      <div class="specs">RUST + TAURI V2 · FSEVENTS ZERO-POLL · BENTO HUD · RESET HORIZON · 5.7 MB MACOS APP</div>
    </div>

    <div class="hud-card">
      <div class="hud-head"><span>LIVE TELEMETRY</span><span>5.7 MB</span></div>
      <div class="bar-row">
        <div class="bar-meta"><span>AGY · 5h</span><strong id="v1" style="color:#10b981">84%</strong></div>
        <div id="b1" class="bar-track"></div>
      </div>
      <div class="bar-row">
        <div class="bar-meta"><span>CDX · Wk</span><strong id="v2" style="color:#06b6d4">55%</strong></div>
        <div id="b2" class="bar-track"></div>
      </div>
      <div class="bar-row">
        <div class="bar-meta"><span>CLD · 5h</span><strong id="v3" style="color:#f59e0b">68%</strong></div>
        <div id="b3" class="bar-track"></div>
      </div>
      <div id="adv" class="advisor-mini">
        <span>OPTIMAL · AGY 84%</span>
        <span>●</span>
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
      // t in [0, 1)
      const angle = t * Math.PI * 2;
      const scanX = -200 + t * 1380;
      document.getElementById("scan").style.transform = "translateX(" + scanX.toFixed(1) + "px)";
      const orbitDeg = (t * 360).toFixed(1);
      document.getElementById("orbit").setAttribute("transform", "rotate(" + orbitDeg + " 63 63)");
      const pulse = 0.55 + 0.45 * Math.sin(angle * 2);
      document.getElementById("liveDot").style.boxShadow = "0 0 " + (6 + pulse * 10).toFixed(1) + "px #10b981";

      const p1 = Math.round(84 + Math.sin(angle) * 2);
      const p2 = Math.round(55 + Math.cos(angle) * 3);
      const p3 = Math.round(68 + Math.sin(angle + 1.4) * 4);
      document.getElementById("pctNum").textContent = String(p1);
      document.getElementById("v1").textContent = p1 + "%";
      document.getElementById("v2").textContent = p2 + "%";
      document.getElementById("v3").textContent = p3 + "%";

      const circ = 339.292;
      const dash = ((p1 / 100) * circ).toFixed(1);
      document.getElementById("ring").setAttribute("stroke-dasharray", dash + " " + circ.toFixed(1));

      renderBar("b1", Math.round((p1 / 100) * 14), "#10b981", angle);
      renderBar("b2", Math.round((p2 / 100) * 14), "#06b6d4", angle + 1);
      renderBar("b3", Math.round((p3 / 100) * 14), "#f59e0b", angle + 2);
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

async function run() {
  // 1. Build latest frontend and serve dist/ directly on 127.0.0.1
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
    const debugPort = 9335;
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
      await sleep(700);
    };

    // === A. ANIMATED HERO BANNER GIF + 2x STATIC HERO PNG ===
    await setViewport(1000, 270, 2);
    await navigate(`${BASE_URL}/__hero__.html`);
    await cdp.evalJS("window.setHeroFrame(0.32)");
    await sleep(40);
    await cdp.screenshot(path.join(OUT_DIR, "hero-banner.png"));

    await setViewport(1000, 270, 1);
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

    // 1. Live Quota Bento HUD + Tactical Advisor + Reset Horizon (Obsidian)
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=obsidian`);
    await cdp.screenshot(path.join(OUT_DIR, "screen-live-quota.png"));

    // 2. Claude Code Focused (Live Hovered 7-Day Activity Inspector + Predictive Sparkline)
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(260);
    await cdp.hoverSelector(".activity-bars-grid .activity-bar-col:nth-child(5)");
    await sleep(160);
    await cdp.screenshot(path.join(OUT_DIR, "screen-claude-activity.png"));

    // 3. My Arsenal — Plasma Slidebar + Pool Summary + Hover Action Capsule
    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=obsidian`);
    await cdp.hoverSelector(".manual-card:first-of-type");
    await sleep(220);
    await cdp.screenshot(path.join(OUT_DIR, "screen-manual-slidebar.png"));

    // 4. Settings Studio — CLIs & Data tab showing live CLI diagnostics
    await navigate(`${BASE_URL}/?demo=1&tab=settings&theme=obsidian`);
    await cdp.clickSelector(".settings-subnav .settings-subtab:nth-child(3)");
    await sleep(220);
    await cdp.screenshot(path.join(OUT_DIR, "screen-settings-studio.png"));

    // 5. 4-Theme Quartet (Obsidian · Midnight · Frosted Glass · Light)
    const tmpMidnight = path.join(FRAMES_DIR, "q-midnight.png");
    const tmpGlass = path.join(FRAMES_DIR, "q-glass.png");
    const tmpLight = path.join(FRAMES_DIR, "q-light.png");

    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=midnight`);
    await cdp.screenshot(tmpMidnight);

    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=glass`);
    // Give Glass theme a subtle macOS wallpaper gradient behind html so translucency pops in static screenshot
    await cdp.evalJS(`(() => {
      document.documentElement.classList.add("is-macos");
      document.body.style.background =
        "radial-gradient(circle at 20% 20%, #0ea5e9 0%, #312e81 42%, #0f172a 100%)";
      document.body.style.padding = "10px";
    })()`);
    await sleep(150);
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
        tmpMidnight,
        "-i",
        tmpGlass,
        "-i",
        tmpLight,
        "-filter_complex",
        "[0:v]scale=330:-1,pad=346:512:8:8:color=#06090f[a];" +
          "[1:v]scale=330:-1,pad=346:512:8:8:color=#06090f[b];" +
          "[2:v]scale=330:-1,pad=346:512:8:8:color=#06090f[c];" +
          "[3:v]scale=330:-1,pad=346:512:8:8:color=#06090f[d];" +
          "[a][b][c][d]hstack=inputs=4,pad=iw+20:ih+20:10:10:color=#06090f",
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

    // Scene 1: Zero-Scroll Bento HUD + Hover across Reset Horizon nodes
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=obsidian`);
    await snap(9);
    const horizonCount = await cdp.evalJS(
      `document.querySelectorAll(".horizon-node").length`,
    );
    for (let i = 1; i <= Math.min(horizonCount || 0, 4); i++) {
      await cdp.hoverSelector(`.horizon-node:nth-of-type(${i})`);
      await sleep(110);
      await snap(3);
    }

    // Scene 2: Focus Claude Code & hover across 7-Day Activity bars live inspector
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(220);
    await snap(5);
    for (const dayIdx of [2, 3, 5, 7]) {
      await cdp.hoverSelector(`.activity-bars-grid .activity-bar-col:nth-child(${dayIdx})`);
      await sleep(90);
      await snap(3);
    }

    // Scene 3: Switch to My Arsenal -> hover capsule -> LIVE DRAG Plasma Slidebar!
    await cdp.clickSelector(".nav-tabs .nav-tab:nth-child(2)");
    await sleep(220);
    await snap(6);

    const railBox = await cdp.evalJS(`(() => {
      const el = document.querySelector(".manual-card:first-of-type .sb-rail-wrap");
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { left: r.left, width: r.width, cy: r.top + r.height / 2 };
    })()`);

    if (railBox) {
      const startX = railBox.left + railBox.width * 0.77;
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

      // Sweep smoothly into crimson low-health warning (<20%)
      for (const ratio of [0.68, 0.56, 0.44, 0.32, 0.22, 0.14]) {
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

      // Sweep smoothly back up to 86%
      for (const ratio of [0.28, 0.46, 0.64, 0.78, 0.86]) {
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
        x: railBox.left + railBox.width * 0.86,
        y: railBox.cy,
        button: "left",
        clickCount: 1,
      });
      await sleep(100);
      await snap(5);
    }

    // Scene 4: Settings Studio — CLIs & Data -> Alerts & Sound Visualizer -> 4-Theme Morph
    await cdp.clickSelector(".nav-tabs .nav-tab:nth-child(3)");
    await sleep(200);
    await snap(5);

    await cdp.clickSelector(".settings-subnav .settings-subtab:nth-child(3)"); // CLIs & Data
    await sleep(200);
    await snap(8);

    await cdp.clickSelector(".settings-subnav .settings-subtab:nth-child(2)"); // Alerts & Sound
    await sleep(200);
    await cdp.clickSelector(".notif-test-grid .secondary-btn:first-child"); // Trigger sound visualizer!
    for (let i = 0; i < 6; i++) {
      await sleep(90);
      await snap(1);
    }

    await cdp.clickSelector(".settings-subnav .settings-subtab:nth-child(1)"); // General -> Theme morph
    await sleep(180);
    await cdp.clickSelector(".segmented-pills .seg-pill:nth-child(2)"); // Midnight
    await sleep(180);
    await snap(6);
    await cdp.clickSelector(".segmented-pills .seg-pill:nth-child(3)"); // Glass
    await sleep(180);
    await snap(6);
    await cdp.clickSelector(".segmented-pills .seg-pill:nth-child(4)"); // Light
    await sleep(180);
    await snap(7);
    await cdp.clickSelector(".segmented-pills .seg-pill:nth-child(1)"); // Obsidian
    await sleep(180);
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
    fs.rmSync(FRAMES_DIR, { recursive: true, force: true });
    fs.rmSync(HERO_FRAMES_DIR, { recursive: true, force: true });
    fs.rmSync(USER_DATA_DIR, { recursive: true, force: true });
  }
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
