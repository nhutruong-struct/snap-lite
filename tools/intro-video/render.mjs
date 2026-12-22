// Renders scene.html to docs/snaplite-intro.mp4 and docs/poster.jpg. Needs Node 22+, ffmpeg, and Edge or Chrome.
//
//   node tools/intro-video/render.mjs                     the video and its poster
//   node tools/intro-video/render.mjs --stills 3,12 out   single frames, to check the scene
//
// Set BROWSER to use another Chromium browser.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';

const FPS = 30, WIDTH = 1920, HEIGHT = 1080, POSTER_AT = 20.4, WINDOWS = 4;
const here = fileURLToPath(new URL('.', import.meta.url)), docs = resolve(here, '../../docs');

const browserPath = [
  process.env.BROWSER,
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
].find(p => p && existsSync(p));
if (!browserPath) throw new Error('No Chromium browser found. Set BROWSER to its path.');

const profile = mkdtempSync(join(tmpdir(), 'snaplite-video-'));
const browser = spawn(browserPath, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`,
  '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--hide-scrollbars', '--force-color-profile=srgb', 'about:blank'], { stdio: 'ignore' });

async function retry(action) {
  for (let i = 0; ; i++) {
    try { return await action(); } catch (e) { if (i >= 60) throw e; await sleep(250); }
  }
}

/** A connection to the browser or one of its pages over the DevTools protocol. */
async function connect(url) {
  const socket = new WebSocket(url), waiting = new Map();
  let last = 0;
  await once(socket, 'open');
  socket.addEventListener('message', ({ data }) => {
    const m = JSON.parse(data), w = waiting.get(m.id);
    if (!w) return;
    waiting.delete(m.id);
    if (m.error) w.reject(new Error(m.error.message)); else w.resolve(m.result);
  });
  return (method, params = {}) => new Promise((resolve, reject) => {
    waiting.set(++last, { resolve, reject });
    socket.send(JSON.stringify({ id: last, method, params }));
  });
}

/** Opens the scene in a window of its own, since a tab in the background is not drawn. */
async function openScene(port, control) {
  const { targetId } = await control('Target.createTarget', { url: 'about:blank', newWindow: true });
  const send = await connect(`ws://127.0.0.1:${port}/devtools/page/${targetId}`);
  const evaluate = async expression => {
    const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  await send('Emulation.setDeviceMetricsOverride', { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: pathToFileURL(join(here, 'scene.html')).href + '#render' });
  const duration = await retry(() => evaluate('document.readyState === "complete" ? document.fonts.ready.then(() => DURATION) : Promise.reject(new Error("loading"))'));
  return {
    duration,
    async picture(t, format = 'png', quality) {
      await evaluate(`seek(${t})`);
      const { data } = await send('Page.captureScreenshot', { format, quality, optimizeForSpeed: format === 'png' });
      return Buffer.from(data, 'base64');
    },
  };
}

let control;
try {
  const port = await retry(() => readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0]);
  const { webSocketDebuggerUrl } = await retry(async () => (await fetch(`http://127.0.0.1:${port}/json/version`)).json());
  control = await connect(webSocketDebuggerUrl);
  const scenes = await Promise.all(Array.from({ length: WINDOWS }, () => openScene(port, control)));

  const stills = process.argv.indexOf('--stills');
  if (stills > 0) {
    const folder = resolve(process.argv[stills + 2]);
    mkdirSync(folder, { recursive: true });
    for (const t of process.argv[stills + 1].split(',')) writeFileSync(join(folder, `${t}.png`), await scenes[0].picture(Number(t)));
  } else {
    mkdirSync(docs, { recursive: true });
    const video = join(docs, 'snaplite-intro.mp4'), frames = Math.round(scenes[0].duration * FPS);
    const ffmpeg = spawn('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', `${FPS}`, '-c:v', 'png', '-i', '-',
      '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-preset', 'slow', '-crf', '20', '-tune', 'animation',
      '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-movflags', '+faststart', video], { stdio: ['pipe', 'inherit', 'inherit'] });
    const closed = once(ffmpeg, 'close');
    for (let i = 0; i < frames; i += WINDOWS) {
      const batch = await Promise.all(scenes.slice(0, frames - i).map((scene, k) => scene.picture((i + k) / FPS)));
      for (const png of batch) if (!ffmpeg.stdin.write(png)) await once(ffmpeg.stdin, 'drain');
    }
    ffmpeg.stdin.end();
    const [code] = await closed;
    if (code) throw new Error(`ffmpeg failed with code ${code}`);
    writeFileSync(join(docs, 'poster.jpg'), await scenes[0].picture(POSTER_AT, 'jpeg', 88));
    console.log(`Wrote ${video}`);
  }
} finally {
  await control?.('Browser.close').catch(() => {});
  if (browser.exitCode === null) await Promise.race([once(browser, 'exit'), sleep(3000)]);
  if (browser.exitCode === null) browser.kill();
  // Edge can hold its profile for a moment after it exits.
  await retry(() => rmSync(profile, { recursive: true, force: true })).catch(() => console.warn(`Could not remove ${profile}`));
}
