// The sound of the demo video: music, and what the mouse and the keys do. All of it is computed here, so nobody else has rights
// in it, and it is the same each time.
const RATE = 48000, TAU = Math.PI * 2;
const hertz = note => 440 * 2 ** ((note - 69) / 12); // notes are numbered as in MIDI
const rise = (t, over) => t < over ? .5 - .5 * Math.cos(Math.PI * t / over) : 1;
const fall = (t, length, over) => t > length - over ? .5 + .5 * Math.cos(Math.PI * (t - length + over) / over) : 1;

/** @param heard What heard() in scene.html returns. Returns a WAV file with 32-bit floats, stereo. */
export function soundOf(heard) {
  const count = Math.round(heard.duration * RATE), empty = () => [new Float32Array(count), new Float32Array(count)];
  const music = empty(), musicInRoom = empty(), hands = empty(), handsInRoom = empty();
  let seed = 7;
  const random = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 31) - 1; // from -1 to 1

  /** Adds what `wave` returns for the seconds since `at`. `pan` goes from -1, left, to 1; `wet` is how much of it the room gets. */
  function add([to, room], at, length, gain, pan, wave, wet) {
    const start = Math.round(at * RATE), n = Math.min(Math.round(length * RATE), count - start);
    const left = gain * Math.cos((pan + 1) * Math.PI / 4), right = gain * Math.sin((pan + 1) * Math.PI / 4);
    for (let i = Math.max(0, -start); i < n; i++) {
      const v = wave(i / RATE);
      to[0][start + i] += v * left; to[1][start + i] += v * right;
      room[0][start + i] += v * left * wet; room[1][start + i] += v * right * wet;
    }
  }
  const play = (...voice) => add([music, musicInRoom], ...voice), touch = (...voice) => add([hands, handsInRoom], ...voice);
  /** Noise between two frequencies. */
  function noise(low, high) {
    const a = 1 - Math.exp(-TAU * high / RATE), b = 1 - Math.exp(-TAU * low / RATE);
    let below = 0, under = 0;
    return () => { below += a * (random() - below); under += b * (below - under); return below - under; };
  }

  // ---- the instruments
  const piano = (at, note, length, gain, pan) => {
    const f = hertz(note), all = length + .7;
    play(at, all, gain, pan, t => rise(t, .004) * fall(t, all, .7) * Math.exp(-t * 1.1)
      * Math.sin(TAU * f * t + 1.15 * Math.exp(-t * 3.2) * Math.sin(TAU * f * t) + .22 * Math.exp(-t * 14) * Math.sin(TAU * f * 7 * t)), .5);
  };
  const pad = (at, note, length, gain) => {
    const all = length + 1.2;
    for (const [off, pan] of [[-.05, -.7], [.05, .7], [0, 0]]) {
      const f = hertz(note + off);
      play(at, all, gain, pan, t => rise(t, .9) * fall(t, all, 1.2) * (Math.sin(TAU * f * t) + .28 * Math.sin(TAU * 2 * f * t + .6) + .1 * Math.sin(TAU * 3 * f * t)), .7);
    }
  };
  const pluck = (at, note, gain, pan) => {
    const f = hertz(note);
    play(at, .7, gain, pan, t => rise(t, .002) * fall(t, .7, .2)
      * (Math.exp(-t * 7) * Math.sin(TAU * f * t) + .35 * Math.exp(-t * 14) * Math.sin(TAU * 2 * f * t) + .12 * Math.exp(-t * 26) * Math.sin(TAU * 4 * f * t)), .45);
  };
  const bell = (at, note, length, gain, pan) => {
    const f = hertz(note), all = length + 1;
    play(at, all, gain, pan, t => rise(t, .006) * fall(t, all, .8) * Math.exp(-t * 1.7)
      * (Math.sin(TAU * f * t + .5 * Math.exp(-t * 5) * Math.sin(TAU * 3 * f * t)) + .18 * Math.sin(TAU * 2 * f * t)), .8);
  };
  const bass = (at, note, length, gain) => {
    const f = hertz(note);
    play(at, length, gain, 0, t => rise(t, .01) * fall(t, length, .08) * Math.exp(-t * .8) * (Math.sin(TAU * f * t) + .3 * Math.sin(TAU * 2 * f * t) + .1 * Math.sin(TAU * 3 * f * t)), 0);
  };
  const kick = (at, gain) => play(at, .3, gain, 0, t => Math.exp(-t * 15) * rise(t, .002) * Math.sin(TAU * (48 * t + 3.2 * (1 - Math.exp(-t * 32)))), 0);
  const shaker = (at, gain) => { const hiss = noise(5000, 11000); play(at, .09, gain, .35, t => hiss() * rise(t, .012) * Math.exp(-t * 48), .1); };
  const rim = (at, gain) => { const hiss = noise(900, 5000); play(at, .16, gain, .15, t => (.8 * hiss() * Math.exp(-t * 34) + .3 * Math.sin(TAU * 410 * t) * Math.exp(-t * 50)) * rise(t, .001), .5); };

  // ---- the piece, in D major: bars of four beats that fill the video, with a chord for each
  const BARS = Math.round(heard.duration / 2.49), BAR = heard.duration / BARS, BEAT = BAR / 4;
  /** The bar in which something in the video begins. */
  const bar = name => Math.floor(heard.moments[name] / BAR + .2);
  const between = (i, ...spans) => spans.some(([from, to]) => i >= bar(from) && i < bar(to));
  const CHORDS = [[38, [57, 61, 64, 66]], [35, [57, 61, 62, 66]], [43, [55, 59, 62, 66]], [45, [55, 59, 62, 64]]]; // Dmaj9, Bm9, Gmaj7, A9sus
  const CALMER = [[40, [55, 59, 62, 66]], [45, [55, 59, 61, 64]], [42, [57, 61, 64, 66]], [43, [57, 59, 62, 66]]]; // Em9, A9, F#m7, Gmaj9
  const MELODY = [ // the beat in the bar, the note, and how many beats it lasts
    [[0, 78, 2], [2, 76, 1], [3, 73, 1]], [[.5, 74, 2.5]], [[0, 71, 1.5], [1.5, 74, 1], [2.5, 78, 1.5]], [[0, 76, 3]],
    [[0, 78, 1], [1, 81, 2], [3, 78, 1]], [[.5, 76, 1.5], [2, 74, 2]], [[0, 71, 1], [1, 74, 1], [2, 76, 2]], [[0, 73, 3]]];
  for (let i = 0; i < BARS - 2; i++) {
    const [root, notes] = (between(i, ['pin', 'setup'], ['settings', 'facts']) ? CALMER : CHORDS)[i % 4], at = i * BAR;
    const on = beat => at + beat * BEAT + (beat % 1 ? .012 : 0); // what is off the beat comes a little late
    const drums = between(i, ['capture/mark', 'pin'], ['setup', 'settings']), end = between(i, ['settings', 'facts']);
    for (const note of notes) pad(at, note, BAR, .016);
    notes.forEach((note, k) => piano(at + k * .012, note, BEAT * 2.2, .05, (k - 1.5) * .25));
    if (drums || end) notes.slice(1).forEach((note, k) => piano(on(2.5) + k * .01, note, BEAT * 1.2, .034, (k - 1) * .3));
    if (between(i, ['press', 'facts'])) {
      bass(at, root, BEAT * 1.6, .15);
      if (!between(i, ['menu', 'setup'])) bass(on(2.5), root + (i % 2 ? 7 : 0), BEAT * 1.1, .11);
      [0, 2, 1, 3, 2, 0, 3, 1].forEach((k, n) => { if (drums || n % 2 === 0 || i % 2) pluck(on(n / 2), notes[k] + 12, (n % 4 ? .036 : .046) * (drums ? 1 : .85), n % 2 ? .45 : -.45); });
    }
    if (drums) {
      kick(at, .3); kick(on(2.5), .2); rim(at + BEAT, .16); rim(at + 3 * BEAT, .18);
      for (let n = 0; n < 8; n++) shaker(on(n / 2), n % 2 ? .2 : .12);
    } else if (end || between(i, ['capture/whole', 'capture/mark'])) for (let n = 0; n < 4; n++) shaker(on(n + .5), .13);
    if (between(i, ['capture/marker', 'again/stamp'], ['instant', 'pin']) || i >= bar('record') && i < bar('settings') - 2)
      for (const [beat, note, beats] of MELODY[i % 8]) bell(at + beat * BEAT, note, beats * BEAT, .042, .1);
  }
  const last = (BARS - 2) * BAR;
  [38, 50, 57, 61, 64, 66, 69].forEach((note, k) => { piano(last + k * .07, note, BAR * 1.7, .06, (k - 3) * .2); if (note > 50) pad(last, note, BAR * 1.6 - 1.2, .015); });
  bell(last + .6, 78, 2, .035, .1);

  // ---- the mouse and the keys: each goes down and comes up
  const click = at => {
    for (const [later, f, gain] of [[0, 2300, .34], [.075, 1900, .187]]) {
      const hiss = noise(1200, 7000);
      touch(at + later, .035, gain, .05, t => rise(t, .0006) * (hiss() * Math.exp(-t * 330) * 1.6 + .5 * Math.sin(TAU * f * t) * Math.exp(-t * 420)), .12);
    }
  };
  const key = (at, gain, pan) => {
    const f = 185 * (1 + .08 * random());
    for (const [later, part] of [[0, .4], [.095, .16]]) {
      const hiss = noise(700, 4200);
      touch(at + later, .07, gain * part, pan, t => rise(t, .0008) * (hiss() * Math.exp(-t * 170) * 1.3 + .6 * Math.sin(TAU * f * t) * Math.exp(-t * 75)), .12);
    }
  };
  const wheel = at => { const hiss = noise(1500, 5000); touch(at, .03, .2, .05, t => rise(t, .0005) * hiss() * Math.exp(-t * 330) * 1.5, .1); };
  const shutter = at => {
    for (const [later, gain] of [[0, .34], [.085, .272]]) { const hiss = noise(1500, 9000); touch(at + later, .09, gain, 0, t => rise(t, .003) * hiss() * Math.exp(-t * 60), .3); }
  };
  const done = at => [[0, 81], [.09, 86]].forEach(([later, note]) => touch(at + later, .5, .05, 0, t => rise(t, .004) * fall(t, .5, .2) * Math.exp(-t * 8) * Math.sin(TAU * hertz(note) * t), .6));
  heard.clicks.forEach(click);
  // Keys that belong together go down one after the other, the last one hardest.
  for (const [at, keys] of heard.keys) keys.split('+').forEach((_, i, { length }) => key(at - (length - 1 - i) * .06, i === length - 1 ? 1 : .6, -.1 + .1 * i));
  heard.typed.forEach(at => key(at, .42, .1 * random()));
  heard.wheel.forEach(wheel);
  for (let at = heard.note[0]; at < heard.note[1]; at += .125 + .03 * random()) key(at, .3, .15 * random());
  heard.pictures.forEach(shutter);
  heard.done.forEach(done);

  // ---- the room: on each side eight combs, one beside the other, and then four all-passes (after Freeverb)
  function reverberate(from, to, gain, decay) {
    for (const side of [0, 1]) {
      const lines = lengths => lengths.map(n => ({ line: new Float32Array(Math.round((n + side * 23) * RATE / 44100)), at: 0, low: 0 }));
      const combs = lines([1557, 1617, 1491, 1422, 1277, 1356, 1188, 1116]), passes = lines([556, 441, 341, 225]);
      for (let i = 0; i < count; i++) {
        const x = (from[0][i] + from[1][i]) * .15 + from[side][i] * .15;
        let y = 0;
        for (const c of combs) {
          const v = c.line[c.at];
          y += v; c.low = v * .65 + c.low * .35; c.line[c.at] = x + c.low * decay;
          if (++c.at === c.line.length) c.at = 0;
        }
        for (const p of passes) {
          const v = p.line[p.at];
          p.line[p.at] = y + v * .5; y = v - y;
          if (++p.at === p.line.length) p.at = 0;
        }
        to[side][i] += y * gain;
      }
    }
  }
  reverberate(musicInRoom, music, .2, .84);
  reverberate(handsInRoom, hands, .16, .6);

  // The music stays 3 dB behind; all of it comes to about -17 LUFS.
  const wav = Buffer.alloc(44 + count * 8);
  wav.write('RIFF', 0); wav.writeUInt32LE(36 + count * 8, 4); wav.write('WAVEfmt ', 8); wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(3, 20); wav.writeUInt16LE(2, 22); wav.writeUInt32LE(RATE, 24); wav.writeUInt32LE(RATE * 8, 28);
  wav.writeUInt16LE(8, 32); wav.writeUInt16LE(32, 34); wav.write('data', 36); wav.writeUInt32LE(count * 8, 40);
  for (let i = 0; i < count; i++) {
    const t = i / RATE, end = fall(t, heard.duration, 1.6);
    for (const side of [0, 1]) wav.writeFloatLE((music[side][i] * .708 * rise(t, .4) + hands[side][i]) * end * 2.188, 44 + i * 8 + side * 4);
  }
  return wav;
}
