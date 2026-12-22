// Crusader's browser sound: spatial one-shots, ambience beds, one mix. No dependencies.
// What a cue plays and how loud, far and often is data: assets/sounds/manifest.json.
//
//   voice: source → air (distance low-pass) → level → panner ┬→ world ─┐
//                                               └→ reverb ──┘         ├→ slow-motion filter ─┐
//   bed:   looped source → level → beds → duck ───────────────────────┘                      │
//   interface and stings (cue.dry) ──────────────────────────────────────────────────────────┤
//                               compressor → limiter → soft clip → volume → speakers ←───────┘

const clamp = (x, lo, hi) => Math.min(hi, Math.max(lo, x));
const gainOf = (db) => 10 ** (db / 20);
const dbOf = (gain) => 20 * Math.log10(Math.max(1e-5, gain));
const xyz = (v) => (v.x === undefined ? v : [v.x, v.y, v.z]);

const DEFAULTS = {
  voices: 44, // one-shots at once, over all cues
  hrtf: 8, // of those, how many near ones get head-related panning
  hrtfReach: 14, // metres
  soundSpeed: 343, // metres per second: far blows are heard after they are seen
  reverb: 0.34, // return level outdoors; walls (arena) raise it
  air: 420, // metres·kHz: the low-pass sits at air / distance kHz
};

export class Soundscape {
  #base;
  #ctx = null;
  // Graph nodes, see the drawing above.
  #out = null;
  #dry = null;
  #world = null;
  #haze = null;
  #hush = null;
  #ducker = null;
  #room = null;
  #roomLevel = null;
  #given;
  #cues = new Map();
  #mix = DEFAULTS;
  #voices = new Set();
  #beds = new Map();
  #levels = {};
  #early = [];
  #muted = false;
  #volume = 1;
  #paused = false;
  #speed = 1;
  #arena = false;
  #ear = { at: [0, 0, 0], forward: [0, 0, -1] };

  // `context` lets a test render through an OfflineAudioContext; the game leaves it out.
  constructor(base = "sounds/", { context = null } = {}) {
    this.#base = base;
    this.#given = context;
  }

  // Fetches the manifest and every clip. Decoding needs no user gesture and no running
  // context, so this can start with the page. A clip that fails is left out with a warning.
  async load() {
    try {
      const answer = await fetch(this.#base + "manifest.json");
      if (!answer.ok) throw new Error("HTTP " + answer.status);
      const manifest = await answer.json();
      this.#mix = { ...DEFAULTS, ...manifest.mix };
      const decoder = this.#given ?? new OfflineAudioContext(1, 1, 44100);
      await Promise.all(
        Object.entries(manifest.cues).map(async ([name, spec]) => {
          const clips = await Promise.all(
            spec.clips.map((file) => this.#fetchClip(decoder, file)),
          );
          const buffers = clips.filter(Boolean);
          if (!buffers.length) return;
          this.#cues.set(name, {
            gain: 0,
            pitch: 0.04,
            level: 1.5,
            voices: 4,
            priority: 50,
            cooldown: 0,
            near: 4,
            reach: 60,
            reverb: 0.25,
            duck: 0,
            dry: false,
            bed: null,
            ...spec,
            buffers,
            last: -1,
            since: -1,
            loudest: 0,
          });
        }),
      );
      if (this.#given) this.unlock();
      this.#mixBeds();
    } catch (error) {
      console.warn("Crusader has no sound:", error);
    }
  }

  async #fetchClip(decoder, file) {
    try {
      const answer = await fetch(this.#base + file);
      if (!answer.ok) throw new Error("HTTP " + answer.status);
      return await decoder.decodeAudioData(await answer.arrayBuffer());
    } catch (error) {
      console.warn("Sound clip " + file + " was left out:", error);
      return null;
    }
  }

  // Browsers only start audio from a click, tap or key. Calling it on every one is right:
  // iOS also interrupts a context on a phone call and needs the next touch to go on.
  unlock() {
    try {
      if (!this.#ctx) this.#build();
      if (this.#ctx.state !== "running" && this.#ctx.resume && !this.#given)
        this.#ctx.resume().then(
          () => {
            const old = performance.now() - 1200;
            for (const [when, name, how] of this.#early.splice(0))
              if (when > old) this.play(name, how);
          },
          () => {},
        );
    } catch (error) {
      console.warn("Crusader has no sound:", error);
    }
  }

  get muted() {
    return this.#muted;
  }
  set muted(on) {
    this.#muted = !!on;
    this.#applyVolume();
  }
  get volume() {
    return this.#volume;
  }
  set volume(v) {
    this.#volume = clamp(+v || 0, 0, 1);
    this.#applyVolume();
  }

  listen(position, forward) {
    const at = [...xyz(position)].slice(0, 3);
    const f = xyz(forward);
    if (![...at, f[0], f[1], f[2]].every(Number.isFinite)) return;
    const size = Math.hypot(f[0], f[1], f[2]);
    if (size > 1e-6)
      this.#ear.forward = [f[0] / size, f[1] / size, f[2] / size];
    this.#ear.at = at;
    if (this.#ctx) this.#placeEar();
  }

  play(name, how = {}) {
    const { at, gain = 1, rate = 1, delay = 0 } = how;
    const ctx = this.#ctx;
    const cue = this.#cues.get(name);
    if (!ctx || !cue || !(gain > 0) || this.#muted) return;
    // A context takes a moment to start after the click. Its clock stands still until then and
    // everything would sound at once, so only the last few cues wait: the horn that opens a
    // battle, not a minute of blows from a tab in the background.
    if (!this.#given && ctx.state !== "running") {
      this.#early.push([performance.now(), name, how]);
      if (this.#early.length > 4) this.#early.shift();
      return;
    }

    const p = at && !cue.dry ? xyz(at) : null;
    if (p && !Number.isFinite(p[0] + p[1] + p[2])) return;
    const away = p ? Math.hypot(...this.#ear.at.map((e, k) => p[k] - e)) : 0;
    const now = ctx.currentTime;
    const start = now + Math.max(0, delay);
    const level =
      gain *
      gainOf(cue.gain + (Math.random() * 2 - 1) * cue.level) *
      (p ? this.#fade(cue, away) : 1);
    if (level < 0.0012) return;

    // One blow of a crowd stands for its neighbours, unless this one is clearly nearer.
    if (
      Math.abs(start - cue.since) < cue.cooldown / 1000 &&
      level < cue.loudest * 1.4
    )
      return;
    const weight = cue.priority + dbOf(level);
    if (!this.#makeRoom(cue, weight, now)) return;
    cue.since = start;
    cue.loudest = level;

    const pick = this.#variant(cue);
    const source = ctx.createBufferSource();
    source.buffer = cue.buffers[pick];
    const speed = rate * (1 + (Math.random() * 2 - 1) * cue.pitch);
    source.playbackRate.value = speed * (cue.dry ? 1 : this.#drag());
    const out = ctx.createGain();
    out.gain.value = level;
    const voice = { cue, source, out, speed, weight, born: start, nodes: [] };

    let tip = source;
    if (away > 8) {
      const air = ctx.createBiquadFilter();
      air.type = "lowpass";
      air.Q.value = 0.3;
      air.frequency.value = clamp((this.#mix.air / away) * 1000, 900, 19000);
      tip = tip.connect(air);
      voice.nodes.push(air);
    }
    tip = tip.connect(out);
    if (p) {
      const panner = this.#panner(p, away);
      voice.near = panner.panningModel === "HRTF";
      tip.connect(panner);
      voice.nodes.push(panner);
      tip = panner;
    }
    tip.connect(cue.dry ? this.#dry : this.#world);
    if (!cue.dry && cue.reverb > 0) {
      const send = ctx.createGain();
      // Far sounds keep their echo while the direct sound fades: that is what tells distance.
      send.gain.value = cue.reverb * (1 + Math.min(1.6, away / 30));
      tip.connect(send).connect(this.#room);
      voice.nodes.push(send);
    }

    const lag = away > 12 ? Math.min(0.25, away / this.#mix.soundSpeed) : 0;
    source.onended = () => this.#drop(voice);
    source.start(start + lag);
    this.#voices.add(voice);
    if (cue.duck) this.#duck(cue.duck * Math.min(1, level * 2));
  }

  // The state of the place, not a change to it: a part left out is off. `drums` is extra.
  scene({ arena = 0, sea = 0, night = 0, battle = 0, drums = 0 } = {}) {
    const n = clamp(+night, 0, 1);
    this.#arena = !!arena;
    this.#levels = {
      day: 1 - n,
      night: n,
      sea: clamp(+sea, 0, 1),
      battle: clamp(+battle, 0, 1),
      drums: clamp(+drums, 0, 1),
    };
    this.#mixBeds();
    this.#placeRoom();
  }

  // Slow motion: everything sinks in pitch by the root of the speed (the full drop turns
  // blows to mush), loses its top end and gains echo.
  time(speed) {
    const s = clamp(Number.isFinite(+speed) ? +speed : 1, 0.05, 4);
    if (s === this.#speed) return;
    this.#speed = s;
    if (!this.#ctx) return;
    const now = this.#ctx.currentTime;
    for (const v of this.#voices)
      if (!v.cue.dry)
        v.source.playbackRate.setTargetAtTime(
          v.speed * this.#drag(),
          now,
          0.05,
        );
    for (const bed of this.#beds.values())
      bed.source?.playbackRate.setTargetAtTime(this.#drag(), now, 0.15);
    this.#haze.frequency.setTargetAtTime(
      s >= 1 ? 20000 : clamp(20000 * s ** 1.5, 1300, 20000),
      now,
      0.08,
    );
    this.#placeRoom();
  }

  pause(on) {
    this.#paused = !!on;
    if (!this.#ctx) return;
    const now = this.#ctx.currentTime;
    this.#hush.gain.setTargetAtTime(this.#paused ? 0.16 : 1, now, 0.12);
    this.#world.gain.setTargetAtTime(this.#paused ? 0 : 1, now, 0.06);
  }

  // ------------------------------------------------------------------------- the graph

  #build() {
    const ctx =
      this.#given ??
      new (window.AudioContext || window.webkitAudioContext)({
        latencyHint: "interactive",
      });
    this.#ctx = ctx;
    const gain = (value = 1) => {
      const g = ctx.createGain();
      g.gain.value = value;
      return g;
    };

    this.#out = gain(0);
    this.#out.connect(ctx.destination);
    // The last word: straight up to 0.8, then bending, never over 0.98.
    const clip = ctx.createWaveShaper();
    clip.curve = Float32Array.from({ length: 4097 }, (_, i) => {
      const x = (i / 2048 - 1) * 2;
      const a = Math.abs(x);
      return (
        Math.sign(x) * (a < 0.8 ? a : 0.8 + 0.18 * Math.tanh((a - 0.8) / 0.18))
      );
    });
    const half = gain(0.5);
    half.connect(clip).connect(this.#out);
    // Web Audio compressors add make-up gain of their own; `trim` takes it back out.
    const press = (threshold, ratio, knee, attack, release, trim) => {
      const c = ctx.createDynamicsCompressor();
      c.threshold.value = threshold;
      c.ratio.value = ratio;
      c.knee.value = knee;
      c.attack.value = attack;
      c.release.value = release;
      const g = gain(gainOf(trim));
      c.connect(g);
      return [c, g];
    };
    const [limiter, limited] = press(-5, 20, 0, 0.001, 0.09, -2.8);
    limited.connect(half);
    const [glue, glued] = press(-20, 2.6, 14, 0.006, 0.2, -3.5);
    glued.connect(limiter);

    this.#dry = gain();
    this.#dry.connect(glue);
    this.#haze = ctx.createBiquadFilter();
    this.#haze.type = "lowpass";
    this.#haze.Q.value = 0.2;
    this.#haze.frequency.value = 20000;
    this.#haze.connect(glue);
    this.#world = gain();
    this.#world.connect(this.#haze);
    this.#hush = gain();
    this.#hush.connect(this.#haze);
    this.#ducker = gain();
    this.#ducker.connect(this.#hush);

    const room = ctx.createConvolver();
    room.normalize = false;
    room.buffer = this.#echo(ctx);
    // Only the upper half echoes; a booming tail would bury the next blow.
    const thin = ctx.createBiquadFilter();
    thin.type = "highpass";
    thin.frequency.value = 240;
    thin.connect(room);
    this.#room = thin;
    this.#roomLevel = gain(this.#mix.reverb);
    room.connect(this.#roomLevel).connect(this.#world);

    if (!this.#given)
      document.addEventListener("visibilitychange", () => {
        if (document.hidden) ctx.suspend().catch(() => {});
        else ctx.resume().catch(() => {});
      });
    const speed = this.#speed;
    this.#speed = 1;
    this.time(speed);
    this.pause(this.#paused);
    this.#placeEar();
    this.#placeRoom();
    this.#applyVolume();
    this.#mixBeds();
  }

  // Open ground between walls: a few separate slaps from 25 to 140 ms, then a thin tail that
  // loses its treble first. Two different channels make it wide.
  #echo(ctx) {
    const rate = ctx.sampleRate;
    const buffer = ctx.createBuffer(2, Math.round(rate * 1.1), rate);
    let seed = 7;
    const random = () => {
      seed = (seed * 16807) % 2147483647;
      return seed / 1073741823.5 - 1;
    };
    for (let c = 0; c < 2; c++) {
      const x = buffer.getChannelData(c);
      let low = 0;
      for (let i = Math.round(rate * 0.018); i < x.length; i++) {
        const t = i / rate;
        const open = Math.max(0.05, 0.6 * Math.exp(-t * 5));
        low += (random() - low) * open;
        x[i] = low * 0.075 * 10 ** (-3 * (t / 0.95)) * Math.min(1, t / 0.05);
      }
      for (let k = 0; k < 9; k++) {
        const t = 0.024 + 0.0135 * k * (1 + 0.16 * random()) + 0.004 * c;
        const at = Math.round(t * rate);
        const size = 0.34 * Math.exp(-t * 14) * (random() > 0 ? 1 : -1);
        // Each slap is smeared over about a millisecond: earth and timber, not glass.
        for (let j = 0; j < rate * 0.0012; j++)
          x[at + j] += size * 0.12 * Math.exp((-j / rate) * 1800);
      }
    }
    return buffer;
  }

  #applyVolume() {
    if (!this.#ctx) return;
    this.#out.gain.setTargetAtTime(
      // Squared, so that the slider feels even.
      this.#muted ? 0 : this.#volume ** 2,
      this.#ctx.currentTime,
      0.02,
    );
  }

  #placeRoom() {
    if (!this.#ctx) return;
    this.#roomLevel.gain.setTargetAtTime(
      this.#mix.reverb * (this.#arena ? 1.5 : 1) * (this.#speed < 1 ? 1.5 : 1),
      this.#ctx.currentTime,
      0.2,
    );
  }

  #placeEar() {
    const ear = this.#ctx.listener;
    const [x, y, z] = this.#ear.at;
    const [fx, fy, fz] = this.#ear.forward;
    // Level ground's up, tipped with the view so it stays square to it even looking down.
    const flat = Math.hypot(fx, fz);
    const up =
      flat < 1e-4 ? [0, 0, -1] : [(-fx * fy) / flat, flat, (-fz * fy) / flat];
    if (ear.positionX) {
      const now = this.#ctx.currentTime;
      const set = (param, value) => param.setTargetAtTime(value, now, 0.015);
      set(ear.positionX, x);
      set(ear.positionY, y);
      set(ear.positionZ, z);
      set(ear.forwardX, fx);
      set(ear.forwardY, fy);
      set(ear.forwardZ, fz);
      set(ear.upX, up[0]);
      set(ear.upY, up[1]);
      set(ear.upZ, up[2]);
    } else {
      ear.setPosition(x, y, z);
      ear.setOrientation(fx, fy, fz, ...up);
    }
  }

  // ------------------------------------------------------------------------- the voices

  // Full level inside `near`, inverse distance beyond, faded to nothing at `reach`.
  #fade(cue, away) {
    if (away >= cue.reach) return 0;
    const edge = Math.min(1, ((cue.reach - away) / cue.reach) * 3);
    return (cue.near / Math.max(cue.near, away)) ** 0.85 * edge;
  }

  #panner(p, away) {
    const panner = this.#ctx.createPanner();
    let close = 0;
    for (const v of this.#voices) if (v.near) close++;
    panner.panningModel =
      away < this.#mix.hrtfReach && close < this.#mix.hrtf
        ? "HRTF"
        : "equalpower";
    // Level and air are the voice's own; the panner only turns with the listener.
    panner.rolloffFactor = 0;
    // A blow at arm's length fills both ears: draw it towards the front.
    const f = this.#ear.forward;
    const pull = clamp(1.6 - away, 0, 1.6);
    const q = p.map((v, k) => v + f[k] * pull);
    if (panner.positionX) {
      panner.positionX.value = q[0];
      panner.positionY.value = q[1];
      panner.positionZ.value = q[2];
    } else panner.setPosition(...q);
    return panner;
  }

  #variant(cue) {
    const count = cue.buffers.length;
    let pick = Math.floor(Math.random() * count);
    if (count > 1 && pick === cue.last)
      pick = (pick + 1 + Math.floor(Math.random() * (count - 1))) % count;
    cue.last = pick;
    return pick;
  }

  // Finds the least worthy voice when the cue or the whole mix is full. Worth is priority plus
  // loudness, less what has already been heard of it.
  #makeRoom(cue, weight, now) {
    const worth = (v) => v.weight - Math.max(0, now - v.born) * 24;
    const worst = (voices) =>
      voices.reduce((a, b) => (worth(b) < worth(a) ? b : a));
    const same = [...this.#voices].filter((v) => v.cue === cue);
    const full =
      same.length >= cue.voices
        ? same
        : this.#voices.size >= this.#mix.voices
          ? [...this.#voices]
          : null;
    if (!full) return true;
    const victim = worst(full);
    if (worth(victim) > weight) return false;
    victim.out.gain.setTargetAtTime(0, now, 0.012);
    victim.source.stop(now + 0.07);
    this.#voices.delete(victim);
    return true;
  }

  #drop(voice) {
    this.#voices.delete(voice);
    voice.source.disconnect();
    voice.out.disconnect();
    for (const node of voice.nodes) node.disconnect();
  }

  #drag() {
    return this.#speed ** 0.5;
  }

  #duck(amount) {
    const now = this.#ctx.currentTime;
    const g = this.#ducker.gain;
    g.cancelScheduledValues(now);
    g.setTargetAtTime(gainOf(-amount), now, 0.04);
    g.setTargetAtTime(1, now + 0.45, 0.9);
  }

  // ------------------------------------------------------------------------- the beds

  #mixBeds() {
    if (!this.#ctx) return;
    const ctx = this.#ctx;
    const now = ctx.currentTime;
    for (const [name, cue] of this.#cues) {
      if (!cue.bed) continue;
      const want = this.#levels[cue.bed] ?? 0;
      let bed = this.#beds.get(name);
      if (want > 0 && !bed) {
        bed = { level: ctx.createGain(), source: null };
        bed.level.gain.value = 0;
        bed.level.connect(this.#ducker);
        const source = ctx.createBufferSource();
        source.buffer = cue.buffers[0];
        source.loop = true;
        source.playbackRate.value = this.#drag();
        source.connect(bed.level);
        source.start(now, Math.random() * source.buffer.duration);
        bed.source = source;
        this.#beds.set(name, bed);
      }
      if (!bed) continue;
      bed.level.gain.cancelScheduledValues(now);
      bed.level.gain.setTargetAtTime(
        want > 0 ? gainOf(cue.gain) * want : 0,
        now,
        0.8,
      );
      if (want === 0) {
        bed.source.stop(now + 5);
        bed.source.onended = () => bed.level.disconnect();
        this.#beds.delete(name);
      }
    }
  }
}
