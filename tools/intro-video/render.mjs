// Renders the demo video in English and Vietnamese to docs/media/, with what the website and the README cut from it.
// Needs Node 22+, Rust, ffmpeg, the tools of WebP (cwebp and img2webp), and Edge or Chrome, on macOS or Linux.
//
//   node tools/intro-video/render.mjs                              everything
//   node tools/intro-video/render.mjs --lang vi                    only one language
//   node tools/intro-video/render.mjs --lang vi --stills 3,12 out  single frames, to check the scene
//   … --reuse                                                      without letting SnapLite draw its pictures again
//   … --sound                                                      only the sound of the videos, which keep their pictures
//   … --cuts                                                       only what is cut from the videos
//
// First the scene draws a made-up desktop, then SnapLite draws its own interface over it, with the texts that it has on
// Windows (rust/crates/snaplite/src/intro_video.rs), then the scene puts everything together, and sound.mjs makes the music
// and the clicks. The pictures in between stay in dist/intro-video/. Set BROWSER to use another Chromium browser.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseArgs } from 'node:util';
import { soundOf } from './sound.mjs';

const FPS = 30, HIGHLIGHTS_FPS = 15, WIDTH = 1920, HEIGHT = 1080, WINDOWS = 4;
const here = fileURLToPath(new URL('.', import.meta.url)), media = resolve(here, '../../docs/media');
const work = resolve(here, '../../dist/intro-video'), rust = resolve(here, '../../rust');

const { values: options, positionals: [stillsFolder, ...others] } = parseArgs({ allowPositionals: true,
  options: { lang: { type: 'string' }, stills: { type: 'string' }, reuse: { type: 'boolean' }, cuts: { type: 'boolean' }, sound: { type: 'boolean' } } });
if (options.lang !== undefined && options.lang !== 'en' && options.lang !== 'vi') throw new Error('--lang is en or vi');
if ((options.stills === undefined) !== (stillsFolder === undefined) || others.length) throw new Error('--stills takes times and one folder');
const languages = options.lang ? [options.lang] : ['en', 'vi'], stills = options.stills?.split(','), cutsOnly = !!options.cuts, soundOnly = !!options.sound, reuse = cutsOnly || soundOnly || !!options.reuse;

// Moments of the scene, see moment() there, with seconds after them.
const POSTER = ['capture/copy', .4];
const CHAPTERS = { open: 'start', choose: 'press', draw: 'capture/mark', share: 'paste', long: 'long', pin: 'pin', later: 'menu', record: 'key', settings: 'settings' };
/** Clips of the website, of the monitor only: from, to, and what is shown before they play. */
const CLIPS = {
  choose: [['capture', 0], ['capture/mark', 0], ['capture/wheel', .2]],
  draw: [['capture/mark', 0], ['again', 0], ['capture/undo', -.1]],
  pin: [['pin', 0], ['menu', 0], ['pinned', 4.5]],
  record: [['setup', 0], ['discard', 0], ['record/rings', 2.2]],
};
/** The animated picture of the README: from, to, and how much faster it runs. */
const HIGHLIGHTS = [[['press', .8], ['capture/whole', 0], 1.25], [['capture/mark', 0], ['capture/undo', 0], 1.9], [['pinned', .2], ['pinned', 5.8], 1.6], [['setup', 1.2], ['record/pause', 0], 1.9]];

const browserPath = [
  process.env.BROWSER,
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
].find(p => p && existsSync(p));
if (!browserPath) throw new Error('No Chromium browser found. Set BROWSER to its path.');

/** Runs a program, with something written to it if given. */
async function program(name, args, input, more = {}) {
  const p = spawn(name, args.map(String), { ...more, stdio: [input ? 'pipe' : 'ignore', 'inherit', 'inherit'] }), closed = once(p, 'close');
  if (input) {
    // A program that ends early closes its input without an error, and waiting for it to take more would never end.
    p.stdin.on('error', () => {});
    await Promise.race([input(p.stdin), closed.then(([code]) => { throw new Error(`${name} ended early with code ${code}`); })]);
  }
  const [code] = await closed;
  if (code) throw new Error(`${name} failed with code ${code}`);
}
/** Writes to a program, waiting while it is busy. */
async function write(stream, data) { if (!stream.write(data)) await once(stream, 'drain'); }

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
async function openScene(port, control, hash) {
  const { targetId } = await control('Target.createTarget', { url: 'about:blank', newWindow: true });
  const send = await connect(`ws://127.0.0.1:${port}/devtools/page/${targetId}`);
  const evaluate = async expression => {
    const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  await send('Emulation.setDeviceMetricsOverride', { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url: pathToFileURL(join(here, 'scene.html')).href + '#' + hash });
  await retry(() => evaluate('document.readyState === "complete" && location.protocol === "file:" ? document.fonts.ready.then(() => true) : Promise.reject(new Error("loading"))'));
  return {
    evaluate,
    duration: await evaluate('ready'),
    async picture(format = 'png', quality) {
      const { data } = await send('Page.captureScreenshot', { format, quality, optimizeForSpeed: format === 'png' });
      return Buffer.from(data, 'base64');
    },
    async frame(t, ...as) {
      await evaluate(`seek(${t})`);
      return this.picture(...as);
    },
    close: () => control('Target.closeTarget', { targetId }),
  };
}

/** Gives a video its sound, or another one. Its pictures stay as they are. */
async function addSound(scene, video) {
  const between = mkdtempSync(join(tmpdir(), 'snaplite-sound-')), sound = join(between, 'sound.wav'), whole = join(between, 'whole.mp4');
  writeFileSync(sound, soundOf(await scene.evaluate('heard()')));
  await program('ffmpeg', ['-y', '-loglevel', 'error', '-i', video, '-i', sound, '-map', '0:v', '-map', '1:a', '-c:v', 'copy',
    '-af', 'alimiter=limit=0.68:attack=3:release=60:level=0:latency=1,aresample=48000', '-c:a', 'aac', '-b:a', '224k', '-movflags', '+faststart', whole]);
  copyFileSync(whole, video);
  rmSync(between, { recursive: true });
}

/** Everything made from a finished video. */
async function cut(scene, lang) {
  const at = async ([name, more]) => +(await scene.evaluate(`moment('${name}')`) + more).toFixed(3), video = join(media, `demo-${lang}.mp4`);
  const encode = (...args) => program('ffmpeg', ['-y', '-loglevel', 'error', ...args]);
  // As PNG files on the way to WebP, which not every ffmpeg can write.
  const between = mkdtempSync(join(tmpdir(), 'snaplite-cut-'));
  const monitor = 'crop=1600:900:160:28,scale=1280:720:flags=lanczos';

  writeFileSync(join(media, `poster-${lang}.jpg`), await scene.frame(await at(POSTER), 'jpeg', 86));
  // Both languages have the same times.
  const chapters = {};
  for (const [id, name] of Object.entries(CHAPTERS)) chapters[id] = +(await at([name, 0])).toFixed(1);
  writeFileSync(join(media, 'chapters.json'), JSON.stringify(chapters) + '\n');

  for (const [name, [from, to, shown]] of Object.entries(CLIPS)) {
    await encode('-ss', await at(from), '-to', await at(to), '-i', video, '-an', '-vf', `${monitor},format=yuv420p`, '-c:v', 'libx264', '-preset', 'slow', '-crf', '27', '-tune', 'animation', '-movflags', '+faststart', join(media, `${name}-${lang}.mp4`));
    const still = join(between, `${name}.png`);
    await program('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-c:v', 'png', '-i', '-', '-vf', monitor, still], async to => to.end(await scene.frame(await at(shown))));
    await program('cwebp', ['-quiet', '-q', 80, still, '-o', join(media, `${name}-${lang}.webp`)]);
  }

  const parts = await Promise.all(HIGHLIGHTS.map(async ([from, to, faster], i) => `[0:v]trim=${await at(from)}:${await at(to)},setpts=(PTS-STARTPTS)/${faster}[v${i}]`));
  await encode('-i', video, '-an', '-filter_complex', `${parts.join(';')};${parts.map((_, i) => `[v${i}]`).join('')}concat=n=${parts.length},fps=${HIGHLIGHTS_FPS},scale=960:-2:flags=lanczos`, join(between, 'highlights-%04d.png'));
  const frames = readdirSync(between).filter(f => f.startsWith('highlights-')).sort().map(f => join(between, f));
  await program('img2webp', ['-loop', 0, '-lossy', '-q', 62, '-m', 5, '-d', Math.round(1000 / HIGHLIGHTS_FPS), ...frames, '-o', join(media, `highlights-${lang}.webp`)]);
  rmSync(between, { recursive: true });
}

/** Lets the scene draw the desktop and SnapLite its interface over it. */
async function drawPictures(port, control, lang) {
  const folder = join(work, lang);
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  const scene = await openScene(port, control, `desktop&lang=${lang}`);
  for (const kind of ['report', 'menu']) {
    await scene.evaluate(`desktop('${kind}')`);
    const png = await scene.picture();
    await program('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-c:v', 'png', '-i', '-', '-pix_fmt', 'bgra', '-f', 'rawvideo', join(folder, `${kind}.raw`)], async to => to.end(png));
  }
  await scene.close();
  // In a folder of its own, so that programs with the texts of another system are not mixed up with those to use.
  const env = { ...process.env, SNAPLITE_INTRO: folder, SNAPLITE_INTRO_LANGUAGE: lang, RUSTFLAGS: '--cfg windows_words', CARGO_TARGET_DIR: join(rust, 'target/intro-video'), CARGO_PROFILE_DEV_OPT_LEVEL: '2' };
  await program('cargo', ['test', '--quiet', '--package', 'snaplite', '--', '--ignored', 'intro_video'], undefined, { cwd: rust, env });
}

let control;
try {
  mkdirSync(media, { recursive: true });
  const port = await retry(() => readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0]);
  const { webSocketDebuggerUrl } = await retry(async () => (await fetch(`http://127.0.0.1:${port}/json/version`)).json());
  control = await connect(webSocketDebuggerUrl);

  for (const lang of languages) {
    if (!reuse) await drawPictures(port, control, lang);
    const scenes = await Promise.all(Array.from({ length: stills || cutsOnly || soundOnly ? 1 : WINDOWS }, () => openScene(port, control, `render&lang=${lang}`)));
    if (stills) {
      const to = resolve(stillsFolder);
      mkdirSync(to, { recursive: true });
      console.log(lang, await scenes[0].evaluate('parts.map(p => p.from.toFixed(2)).join(" ") + ", ends " + DURATION.toFixed(2)'));
      for (const t of stills) writeFileSync(join(to, `${lang}-${t}.png`), await scenes[0].frame(Number(t)));
    } else if (soundOnly) {
      await addSound(scenes[0], join(media, `demo-${lang}.mp4`));
    } else if (!cutsOnly) {
      const video = join(media, `demo-${lang}.mp4`), frames = Math.round(scenes[0].duration * FPS);
      await program('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'image2pipe', '-framerate', `${FPS}`, '-c:v', 'png', '-i', '-',
        '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-preset', 'slow', '-crf', '22', '-tune', 'animation',
        '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-movflags', '+faststart', video], async to => {
        for (let i = 0; i < frames; i += WINDOWS)
          for (const png of await Promise.all(scenes.slice(0, frames - i).map((scene, k) => scene.frame((i + k) / FPS)))) await write(to, png);
        to.end();
      });
      await addSound(scenes[0], video);
      console.log(`Wrote ${video}, ${scenes[0].duration.toFixed(1)} s`);
    }
    if (!stills && !soundOnly) await cut(scenes[0], lang);
    await Promise.all(scenes.map(s => s.close()));
  }
} finally {
  await control?.('Browser.close').catch(() => {});
  if (browser.exitCode === null) await Promise.race([once(browser, 'exit'), sleep(3000)]);
  if (browser.exitCode === null) browser.kill();
  // Edge can hold its profile for a moment after it exits.
  await retry(() => rmSync(profile, { recursive: true, force: true })).catch(() => console.warn(`Could not remove ${profile}`));
}
