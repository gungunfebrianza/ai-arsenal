import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const CHROME_CANDIDATES = [
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
];

const CHROME_PATH = CHROME_CANDIDATES.find((p) => fs.existsSync(p));
if (!CHROME_PATH) {
  throw new Error("Chrome or Edge executable not found.");
}

const OUT_DIR = path.resolve("docs", "assets");
const FRAMES_DIR = path.join(os.tmpdir(), `ai-arsenal-frames-${Date.now()}`);
const USER_DATA_DIR = path.join(os.tmpdir(), `ai-arsenal-chrome-${Date.now()}`);
fs.mkdirSync(OUT_DIR, { recursive: true });
fs.mkdirSync(FRAMES_DIR, { recursive: true });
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

  async clickSelector(selector) {
    const box = await this.evalJS(`(() => {
      const el = document.querySelector(${JSON.stringify(selector)});
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
    })()`);
    if (!box) throw new Error(`Selector not found: ${selector}`);
    await this.send("Input.dispatchMouseEvent", {
      type: "mouseMoved",
      x: box.x,
      y: box.y,
    });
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

async function run() {
  // 1. Build latest frontend and serve dist/ directly on 127.0.0.1
  execFileSync(
    process.platform === "win32" ? "cmd.exe" : "npm",
    process.platform === "win32" ? ["/c", "npm", "run", "build"] : ["run", "build"],
    { stdio: "ignore" },
  );
  const { server, port } = await startStaticDistServer(path.resolve("dist"));
  const BASE_URL = `http://127.0.0.1:${port}`;

  let chrome = null;
  let cdp = null;

  try {

    // 2. Launch headless Chrome with CDP
    const debugPort = 9333;
    chrome = spawn(
      CHROME_PATH,
      [
        "--headless=new",
        `--remote-debugging-port=${debugPort}`,
        `--user-data-dir=${USER_DATA_DIR}`,
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--window-size=440,660",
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

    const setViewport = async (scale) => {
      await cdp.send("Emulation.setDeviceMetricsOverride", {
        width: 440,
        height: 660,
        deviceScaleFactor: scale,
        mobile: false,
      });
    };

    const navigate = async (url) => {
      await cdp.send("Page.navigate", { url });
      await sleep(750);
    };

    // === HIGH-RES 2x RETINA STATIC SCREENSHOTS ===
    await setViewport(2);

    // 1. Live Quota (Obsidian)
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=obsidian`);
    await cdp.screenshot(path.join(OUT_DIR, "screen-live-quota.png"));

    // 2. Claude Code Focused (7-Day Activity Spark-Bars + Live Quota)
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(300);
    await cdp.screenshot(path.join(OUT_DIR, "screen-claude-activity.png"));

    // 3. My Arsenal — Plasma Slidebar (Obsidian)
    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=obsidian`);
    await cdp.screenshot(path.join(OUT_DIR, "screen-manual-slidebar.png"));

    // 4. Midnight Theme (My Arsenal) & Light Theme (Live Quota) for 3-up Trio
    const tmpMidnight = path.join(FRAMES_DIR, "trio-midnight.png");
    const tmpLight = path.join(FRAMES_DIR, "trio-light.png");
    await navigate(`${BASE_URL}/?demo=1&tab=manual&theme=midnight`);
    await cdp.screenshot(tmpMidnight);
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=light`);
    await cdp.screenshot(tmpLight);

    // Compose crisp 3-Theme Trio side-by-side banner using ffmpeg
    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-i",
        path.join(OUT_DIR, "screen-live-quota.png"),
        "-i",
        tmpMidnight,
        "-i",
        tmpLight,
        "-filter_complex",
        "[0:v]scale=400:-1,pad=424:624:12:12:color=#06090f[a];" +
          "[1:v]scale=400:-1,pad=424:624:12:12:color=#06090f[b];" +
          "[2:v]scale=400:-1,pad=424:624:12:12:color=#06090f[c];" +
          "[a][b][c]hstack=inputs=3,pad=iw+24:ih+24:12:12:color=#06090f",
        path.join(OUT_DIR, "screen-themes-trio.png"),
      ],
      { stdio: "ignore" },
    );

    // === REAL INTERACTIVE MOTION GIF (1x crisp 440x660) ===
    await setViewport(1);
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

    // Scene 1: Live Quota Overview (Obsidian)
    await navigate(`${BASE_URL}/?demo=1&tab=live&theme=obsidian`);
    await snap(10);

    // Scene 2: Focus Codex via Arsenal Pulse ring
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(2)");
    await sleep(220);
    await snap(9);

    // Scene 3: Focus Claude Code via Arsenal Pulse ring (shows 7-Day Activity Bars)
    await cdp.clickSelector(".pulse-strip .pulse-card:nth-child(3)");
    await sleep(220);
    await snap(12);

    // Scene 4: Switch to My Arsenal & LIVE DRAG the glowing Plasma Slidebar!
    await cdp.clickSelector(".nav-tabs .nav-tab:nth-child(2)");
    await sleep(250);
    await snap(7);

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
      await sleep(60);
      await snap(2);

      // Drag smoothly down to 16% (triggers crimson low-health glow + floating delta pill!)
      const sweepDown = [0.70, 0.60, 0.50, 0.40, 0.30, 0.22, 0.16];
      for (const ratio of sweepDown) {
        const x = railBox.left + railBox.width * ratio;
        await cdp.send("Input.dispatchMouseEvent", {
          type: "mouseMoved",
          x,
          y: railBox.cy,
          buttons: 1,
        });
        await sleep(55);
        await snap(2);
      }
      await snap(4);

      // Drag smoothly back up to 88%
      const sweepUp = [0.28, 0.42, 0.56, 0.70, 0.80, 0.88];
      for (const ratio of sweepUp) {
        const x = railBox.left + railBox.width * ratio;
        await cdp.send("Input.dispatchMouseEvent", {
          type: "mouseMoved",
          x,
          y: railBox.cy,
          buttons: 1,
        });
        await sleep(55);
        await snap(2);
      }

      await cdp.send("Input.dispatchMouseEvent", {
        type: "mouseReleased",
        x: railBox.left + railBox.width * 0.88,
        y: railBox.cy,
        button: "left",
        clickCount: 1,
      });
      await sleep(120);
      await snap(6);
    }

    // Scene 5: Switch to Settings -> Midnight -> Light -> Obsidian
    await cdp.clickSelector(".nav-tabs .nav-tab:nth-child(3)");
    await sleep(220);
    await snap(6);

    await cdp.clickSelector(".segmented-pills.is-four .seg-pill:nth-child(2)"); // Midnight
    await sleep(200);
    await snap(7);

    await cdp.clickSelector(".segmented-pills.is-four .seg-pill:nth-child(3)"); // Light
    await sleep(200);
    await snap(8);

    await cdp.clickSelector(".segmented-pills.is-four .seg-pill:nth-child(1)"); // Obsidian
    await sleep(200);
    await snap(4);

    // Encode crisp high-palette GIF via ffmpeg
    const palettePath = path.join(FRAMES_DIR, "palette.png");
    const gifPath = path.join(OUT_DIR, "ai-arsenal-motion.gif");
    const framePattern = path.join(FRAMES_DIR, "frame_%04d.png");

    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-framerate",
        "9",
        "-i",
        framePattern,
        "-vf",
        "palettegen=max_colors=256:stats_mode=diff",
        palettePath,
      ],
      { stdio: "ignore" },
    );

    execFileSync(
      "ffmpeg",
      [
        "-y",
        "-framerate",
        "9",
        "-i",
        framePattern,
        "-i",
        palettePath,
        "-lavfi",
        "paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle",
        "-loop",
        "0",
        gifPath,
      ],
      { stdio: "ignore" },
    );

    console.log(
      `Captured ${frameIdx} frames -> ${gifPath} (${(fs.statSync(gifPath).size / 1024).toFixed(1)} KB)`,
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
    fs.rmSync(USER_DATA_DIR, { recursive: true, force: true });
  }
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
