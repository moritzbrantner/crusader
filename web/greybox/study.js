// The slash viewer: one man alone strikes from any side round the circle, seen from several sides
// at once. It gives the rules the same strokes of the mouse a player would, nothing else.
import * as T from "three";

const $ = (id) => document.getElementById(id);
/** Where the eye stands: turned round him from his front, raised, radians. */
const VIEWS = {
  front: ["From the front", 0.35, 0.05],
  right: ["His right", Math.PI / 2, 0.05],
  back: ["From behind", Math.PI - 0.3, 0.2],
  left: ["His left", -Math.PI / 2, 0.05],
  above: ["From above", Math.PI, 1.45],
};
const FOUR = ["front", "right", "back", "left"];
const FAR = 3.7,
  STEP = 15,
  TRAIL = 256,
  NARROW = 700;

export class Study {
  constructor(canvas, stage) {
    this.canvas = canvas;
    this.angle = 45;
    this.strokes = [];
    this.speed = 0.25;
    this.paused = false;
    this.act = "rest";
    this.t = 0;
    this.eyes = Object.fromEntries(
      Object.entries(VIEWS).map(([k, [, turn, up]]) => [
        k,
        { turn, up, far: FAR },
      ]),
    );
    this.trail = ribbon();
    this.points = [];
    stage.add(this.trail);
    this.listen();
    this.turnTo(this.angle);
  }

  /** The kinds of slash: name and where each begins and ends, degrees clockwise from above. */
  know(strokes) {
    this.strokes = strokes;
    const at = (d) =>
      [Math.sin, (a) => -Math.cos(a)].map((f) =>
        (50 * f((d * Math.PI) / 180)).toFixed(2),
      );
    $("studyParts").innerHTML = strokes
      .map(
        ([, from, to]) =>
          `<path d="M0 0L${at(from)}A50 50 0 0 1 ${at(to)}Z" stroke="#b9bfc3"/>`,
      )
      .join("");
    this.turnTo(this.angle);
  }

  /** What the address asks for: `angle`, `speed`, `views`, `round` and `stab`. */
  read(q) {
    if (q.has("angle")) this.turnTo(+q.get("angle") || 0);
    if (q.has("speed")) $("studySpeed").value = q.get("speed");
    if (q.has("views")) $("studyViews").value = q.get("views");
    $("studyRound").checked = q.has("round");
    $("studyStab").checked = q.has("stab");
    this.turnTo(this.angle);
    this.speed = +$("studySpeed").value || 0.25;
    this.name();
  }

  turnTo(degrees) {
    this.angle = ((Math.round(degrees) % 360) + 360) % 360;
    const a = (this.angle * Math.PI) / 180;
    this.side = [Math.sin(a), Math.cos(a)];
    $("studyAngle").value = this.angle;
    // Where one stroke ends another begins; the last one that holds this side.
    const k = this.strokes.findIndex(([, from, to]) =>
      from < to
        ? this.angle >= from && this.angle < to
        : this.angle >= from || this.angle < to,
    );
    const words = $("studyStab").checked
      ? `Stab from the ${this.high() ? "shoulder" : "hip"}`
      : (this.strokes[k]?.[0] ?? "");
    [...$("studyParts").children].forEach((part, i) =>
      part.setAttribute("fill", i === k ? "#cfe0f3" : "#fff"),
    );
    $("studyAngle").setAttribute("aria-valuetext", `${words}, ${this.angle}°`);
    $("studySide").textContent = `${words} · ${this.angle}°`;
    $("studyHand").setAttribute("transform", `rotate(${this.angle})`);
  }

  /** Pointed up, a stab comes over the shoulder. */
  high() {
    return Math.abs(((this.angle + 180) % 360) - 180) <= 30;
  }

  begin() {
    this.act = "rest";
    this.t = 0;
    this.points.length = 0;
    this.show();
  }

  /** What the player would be doing: flags and the way the mouse goes, in dial units. */
  hands(me, dt) {
    this.t += dt;
    const stab = $("studyStab").checked;
    if (this.act === "rest" && this.t > 0.45 && me.act === "ready")
      this.go("wind");
    // Held until the weapon is back, and a moment more to be seen.
    else if (this.act === "wind" && this.t > (stab ? 0.4 : 0.85) && me.ready)
      this.go("strike");
    else if (this.act === "strike" && this.t > 0.1 && me.act === "ready") {
      if ($("studyRound").checked && !stab) this.turnTo(this.angle + STEP);
      this.go("rest");
    }
    // For a stab the mouse only goes up a little before the button goes down.
    const begins =
      this.act === "rest" || (this.act === "wind" && this.t < 0.02);
    const up = stab && this.high() && begins ? 0.3 : 0;
    if (this.act !== "wind") return [0, 0, up];
    return stab ? [4, 0, up] : [1, this.side[0] * 0.3, this.side[1] * 0.3];
  }
  go(act) {
    this.act = act;
    this.t = 0;
  }

  /** Remembers where the blade went. */
  follow(me) {
    const cutting = me.act === "cut" || me.act === "thrust";
    if (cutting && !this.cutting) this.points.length = 0;
    this.cutting = cutting;
    if (cutting && this.points.length < TRAIL)
      this.points.push([me.arms[0], me.arms[1]]);
  }
  show() {
    const n = this.points.length,
      { position, color } = this.trail.geometry.attributes;
    this.points.forEach(([hand, tip], i) => {
      const at = (u) => hand.map((h, k) => h + (tip[k] - h) * u);
      position.setXYZ(i * 2, ...at(0.6));
      position.setXYZ(i * 2 + 1, ...tip);
      const strong = 0.25 + (0.45 * i) / n;
      color.setXYZW(i * 2, 0.12, 0.44, 0.77, 0);
      color.setXYZW(i * 2 + 1, 0.12, 0.44, 0.77, strong);
    });
    this.trail.geometry.setDrawRange(0, Math.max(0, n - 1) * 6);
    position.needsUpdate = color.needsUpdate = true;
  }

  /** Which views are open, and where on the canvas: x, y, width, height from its top left. */
  sights() {
    const asked = $("studyViews").value;
    // On a narrow screen the panel lies below the views.
    const tall =
      innerWidth < NARROW ? 1 - $("study").offsetHeight / innerHeight : 1;
    if (asked !== "four") return [[asked, 0, 0, 1, tall]];
    return FOUR.map((k, i) => [
      k,
      (i % 2) / 2,
      i < 2 ? 0 : tall / 2,
      0.5,
      tall / 2,
    ]);
  }

  /** Puts the camera where this view is seen from. */
  aim(camera, key, me, aspect) {
    const eye = this.eyes[key],
      a = me.yaw + eye.turn,
      flat = Math.cos(eye.up) * eye.far;
    const [x, , z] = me.pos;
    // The front of a man who has not turned looks down -z. A tall view stands further off.
    const wide = Math.max(1, 0.8 / aspect);
    camera.position.set(
      x - Math.sin(a) * flat * wide,
      1.15 + Math.sin(eye.up) * eye.far * wide,
      z - Math.cos(a) * flat * wide,
    );
    camera.up.set(0, 1, 0);
    camera.lookAt(x, 1.15, z);
    camera.fov = 42;
    camera.aspect = aspect;
    camera.updateProjectionMatrix();
  }

  name() {
    if (!this.open) return;
    const box = $("studyNames");
    // Between four views there is room in the middle, over one there is not.
    $("study").className = $("studyViews").value === "four" ? "" : "aside";
    box.replaceChildren(
      ...this.sights().map(([k, x, y]) => {
        const s = document.createElement("span");
        s.textContent = VIEWS[k][0];
        // Away from the panel in the middle.
        s.style[x ? "right" : "left"] = "12px";
        s.style.top = `calc(${y * 100}% + 10px)`;
        return s;
      }),
    );
  }

  listen() {
    const dial = $("studyDial");
    const point = (e) => {
      const r = dial.getBoundingClientRect(),
        x = e.clientX - r.left - r.width / 2,
        y = r.top + r.height / 2 - e.clientY;
      if (Math.hypot(x, y) > 6) this.turnTo((Math.atan2(x, y) * 180) / Math.PI);
    };
    dial.onpointerdown = (e) => {
      dial.setPointerCapture(e.pointerId);
      $("studyRound").checked = false;
      point(e);
    };
    dial.onpointermove = (e) => {
      if (dial.hasPointerCapture(e.pointerId)) point(e);
    };
    $("studyAngle").oninput = () => {
      $("studyRound").checked = false;
      this.turnTo(+$("studyAngle").value);
    };
    $("studySpeed").onchange = () => (this.speed = +$("studySpeed").value);
    $("studyViews").onchange = () => this.name();
    $("studyStab").onchange = () => this.turnTo(this.angle);
    $("studyPause").onclick = () => this.pause();
    // Dragging a view turns it, the wheel brings it nearer.
    let held = null;
    const under = (e) =>
      this.sights().find(
        ([, x, y, w, h]) =>
          e.clientX / innerWidth >= x &&
          e.clientX / innerWidth < x + w &&
          e.clientY / innerHeight >= y &&
          e.clientY / innerHeight < y + h,
      )?.[0];
    this.canvas.addEventListener("pointerdown", (e) => {
      if (!this.open) return;
      held = this.eyes[under(e)] ?? null;
      this.canvas.setPointerCapture(e.pointerId);
    });
    this.canvas.addEventListener("pointermove", (e) => {
      if (!this.open || !held || !e.buttons) return;
      held.turn += e.movementX * 0.008;
      held.up = T.MathUtils.clamp(held.up + e.movementY * 0.006, -0.25, 1.5);
    });
    this.canvas.addEventListener("pointerup", () => (held = null));
    this.canvas.addEventListener(
      "wheel",
      (e) => {
        const eye = this.open && this.eyes[under(e)];
        if (!eye) return;
        eye.far = T.MathUtils.clamp(
          eye.far * Math.exp(e.deltaY * 0.001),
          1.2,
          8,
        );
      },
      { passive: true },
    );
  }
  pause() {
    this.paused = !this.paused;
    $("studyPause").textContent = this.paused ? "Go on" : "Pause";
  }

  set shown(on) {
    this.open = on;
    this.trail.visible = on;
    $("study").hidden = $("studyNames").hidden = !on;
    this.canvas.style.touchAction = on ? "none" : "";
    if (on) this.name();
  }
}

function ribbon() {
  const g = new T.BufferGeometry(),
    index = [];
  for (let i = 0; i < TRAIL - 1; i++)
    index.push(i * 2, i * 2 + 1, i * 2 + 2, i * 2 + 1, i * 2 + 3, i * 2 + 2);
  const room = (n) =>
    new T.Float32BufferAttribute(new Float32Array(TRAIL * 2 * n), n);
  g.setAttribute("position", room(3));
  g.setAttribute("color", room(4));
  g.setIndex(index);
  const mesh = new T.Mesh(
    g,
    new T.MeshBasicMaterial({
      vertexColors: true,
      transparent: true,
      side: T.DoubleSide,
      depthWrite: false,
    }),
  );
  mesh.frustumCulled = false;
  mesh.renderOrder = 4;
  return mesh;
}
