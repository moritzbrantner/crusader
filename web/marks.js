import * as T from "three";

// How the fight stands, over the heads of those who fight it: a mark for every foe near enough to
// matter, a dot for friends, and arrows round the crosshair to dangers out of the picture. What
// each foe does is worked out in crusader-cues/src/coach.rs, for the desktop as well.
const DANGER = "#f2321b",
  FAR = "#ff7f22",
  CHANCE = "#ffcb45",
  GUARDED = "#7cbaff",
  FOE = "#f5dec2a0",
  SHADE = "#000a";
const head = new T.Vector3(),
  look = new T.Vector3();

export class Marks {
  constructor(canvas) {
    this.canvas = canvas;
    this.pen = canvas.getContext("2d");
  }
  clear() {
    this.pen.setTransform(1, 0, 0, 1, 0, 0);
    this.pen.clearRect(0, 0, this.canvas.width, this.canvas.height);
  }
  draw(state, camera) {
    const { canvas, pen } = this;
    const [w, h, dpr] = [
      innerWidth,
      innerHeight,
      Math.min(devicePixelRatio, 2),
    ];
    if (canvas.width !== Math.round(w * dpr))
      canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr))
      canvas.height = Math.round(h * dpr);
    this.clear();
    const me = state.actors[state.me];
    if (!me) return;
    pen.setTransform(dpr, 0, 0, dpr, 0, 0);
    pen.lineCap = pen.lineJoin = "round";
    camera.updateMatrixWorld();
    // Where his head is in the picture, if it is, and how large to draw there.
    const over = (s) => {
      head.set(s.p[0], s.p[1] + (s.mount === null ? 2.25 : 2.97), s.p[2]);
      const far = head.distanceTo(camera.position);
      head.project(camera);
      if (Math.abs(head.x) > 1 || Math.abs(head.y) > 1 || head.z > 1) return;
      return [(0.5 + head.x / 2) * w, (0.5 - head.y / 2) * h, far];
    };
    state.actors.forEach((s, i) => {
      if (!s || s.team !== me.team || i === state.me) return;
      const at = over(s);
      if (!at || at[2] > 45) return;
      pen.globalAlpha = T.MathUtils.clamp(1 - at[2] / 45, 0.2, 0.8);
      this.dot(at[0], at[1], 3.5, "#78beff");
      pen.globalAlpha = 1;
    });
    // The most pressing last, over the others.
    for (const mark of [...state.marks].reverse()) {
      const foe = state.actors[mark[0]];
      const at = foe && over(foe);
      if (at) this.mark(mark, at, state);
      else if (foe) this.beyond(mark, foe, me, camera, w, h);
    }
  }
  mark([, what, reach, side, now], [x, y, far], state) {
    const { pen } = this;
    pen.save();
    pen.translate(x, y);
    const k = T.MathUtils.clamp(5 / far, 0.7, 1.25);
    pen.scale(k, k);
    if (what === "strikes" || what === "stabs") {
      const colour = now ? CHANCE : DANGER;
      this.dot(0, 0, 18, SHADE);
      this.arc(14, 0, 180, 1.5, DANGER);
      this.arc(14, side, 38, 6, colour);
      if (what === "stabs") this.dot(0, 0, 4.5, colour);
    } else if (what === "charges") {
      this.arrow(0, -4, 0, 1, 15, 5, FAR);
      this.arrow(0, 7, 0, 1, 15, 5, FAR);
    } else if (what === "aims") {
      this.dot(0, 0, 12, SHADE);
      this.arc(9, 0, 180, 2.5, FAR);
      this.dot(0, 0, 3, FAR);
    } else if (what === "guards") {
      this.dot(0, 0, 12, SHADE);
      this.arc(9, side ?? 0, side === null ? 180 : state.covers, 3.5, GUARDED);
    } else if (what === "open" && reach) {
      this.arrow(0, 6 + Math.sin(state.time * 9) * 2.5, 0, 1, 18, 5.5, CHANCE);
    } else {
      this.dot(0, 0, reach ? 6.5 : 4.7, SHADE);
      this.dot(0, 0, reach ? 5 : 3.2, reach ? CHANCE : FOE);
    }
    pen.restore();
  }
  /** A danger out of the picture: an arrow round the crosshair, up for ahead of the soldier. */
  beyond([, what], foe, me, camera, w, h) {
    if (!["strikes", "stabs", "charges", "aims"].includes(what)) return;
    camera.getWorldDirection(look);
    const x = foe.p[0] - me.p[0],
      z = foe.p[2] - me.p[2];
    const far = Math.hypot(x, z) * Math.hypot(look.x, look.z) || 1;
    const right = (look.x * z - look.z * x) / far,
      ahead = (look.x * x + look.z * z) / far;
    const r = Math.min(112, w * 0.3, h * 0.3);
    this.arrow(
      w / 2 + right * r,
      h / 2 - ahead * r,
      right,
      -ahead,
      20,
      6,
      what === "strikes" || what === "stabs" ? DANGER : FAR,
    );
  }
  dot(x, y, r, colour) {
    const { pen } = this;
    pen.fillStyle = colour;
    pen.beginPath();
    pen.arc(x, y, r, 0, 2 * Math.PI);
    pen.fill();
  }
  /** Part of a ring: `half` degrees to both sides of `side`, clockwise from above. */
  arc(r, side, half, width, colour) {
    const { pen } = this,
      at = (d) => ((d - 90) * Math.PI) / 180;
    pen.strokeStyle = colour;
    pen.lineWidth = width;
    pen.beginPath();
    pen.arc(0, 0, r, at(side - half), at(side + half));
    pen.stroke();
  }
  /** An arrowhead with its point at (x, y), pointing along (dx, dy), on a dark edge. */
  arrow(x, y, dx, dy, long, width, colour) {
    const { pen } = this,
      l = long * 0.7;
    pen.beginPath();
    pen.moveTo(x - (dx + dy) * l, y - (dy - dx) * l);
    pen.lineTo(x, y);
    pen.lineTo(x - (dx - dy) * l, y - (dy + dx) * l);
    pen.strokeStyle = SHADE;
    pen.lineWidth = width * 1.7;
    pen.stroke();
    pen.strokeStyle = colour;
    pen.lineWidth = width;
    pen.stroke();
  }
}
