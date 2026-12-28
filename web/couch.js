import {
  controllerEndpoint,
  inviteQr,
  pairController,
  playController,
} from "@moritzbrantner/phone-controller/phone-controller";

const params = new URLSearchParams(location.search);
const $ = (id) => document.getElementById(id);
const buttons = ["Strike", "Guard", "Kick", "Swap", "Sprint", "Jump"].map(
  (label) => ({ label, action: label }),
);
const keys = [
  [
    "KeyW",
    "KeyA",
    "KeyS",
    "KeyD",
    "KeyT",
    "KeyF",
    "KeyG",
    "KeyH",
    "KeyQ",
    "KeyE",
    "KeyZ",
    "KeyX",
    "KeyC",
    "KeyV",
  ],
  [
    "ArrowUp",
    "ArrowLeft",
    "ArrowDown",
    "ArrowRight",
    "KeyI",
    "KeyJ",
    "KeyK",
    "KeyL",
    "KeyU",
    "KeyO",
    "KeyN",
    "KeyM",
    "Comma",
    "Period",
  ],
];

function host() {
  const invite = $("invite"),
    play = $("play");
  let running = false,
    round,
    pending;
  function pause() {
    if (running) {
      round.pause();
      play.textContent = "Resume";
    }
    running = false;
    for (const seat of seats) seat.clear();
  }
  function seat(index) {
    const player = index + 1;
    const panel = $("seat").content.firstElementChild.cloneNode(true);
    document.querySelector("main").append(panel);
    panel.dataset.player = player;
    panel.querySelector("strong").textContent = "Player " + player;
    const pair = panel.querySelector("button");
    const keyboard = new Set();
    let close,
      paired = false,
      axes,
      held,
      pulses;
    function clear() {
      keyboard.clear();
      axes = [0, 0, 0, 0];
      held = pulses = 0;
    }
    function edge(i, down) {
      if (!running) return;
      const bit = 1 << i;
      if (down) {
        held |= bit;
        pulses |= bit;
      } else held &= ~bit;
    }
    function disconnect(message = "Pair phone") {
      close?.();
      close = undefined;
      paired = false;
      clear();
      pair.textContent = message;
    }
    disconnect();
    pair.onclick = () => {
      pause();
      if (paired) {
        disconnect();
        return;
      }
      invite.querySelector("h2").textContent = "Player " + player;
      const box = invite.querySelector("div");
      box.textContent = "Creating invite…";
      invite.showModal();
      pending = () => disconnect();
      close = pairController({
        apiBase: controllerEndpoint(),
        player,
        buttons,
        edge: (action, down) =>
          edge(
            buttons.findIndex((b) => b.action === action),
            down,
          ),
        sticks: (values) => {
          if (running) axes = values;
        },
        invite(url) {
          const link = document.createElement("a");
          link.href = url.href;
          link.textContent = "Open controller";
          link.target = "_blank";
          link.rel = "noopener";
          box.replaceChildren(inviteQr(url), link);
        },
        connected() {
          pending = undefined;
          paired = true;
          pair.textContent = "Disconnect phone";
          invite.close();
        },
        lost() {
          pause();
          if (!paired) {
            pending = undefined;
            invite.close();
          }
          disconnect("Reconnect phone");
        },
      });
    };
    function key(code, down) {
      const i = keys[index].indexOf(code);
      if (!running || paired || i < 0) return false;
      if (i >= 8) edge(i - 8, down);
      else if (down) keyboard.add(i);
      else keyboard.delete(i);
      return true;
    }
    const axis = (a, b) => Number(keyboard.has(a)) - Number(keyboard.has(b));
    const name = panel.querySelector("span"),
      health = panel.querySelector("progress"),
      action = panel.querySelector("small");
    return {
      clear,
      key,
      sample() {
        const [x, y, dx, dy] = paired
          ? axes.map((v) => v / 100)
          : [axis(3, 1), axis(2, 0), axis(7, 5), axis(6, 4)];
        const flags = held | pulses;
        pulses = 0;
        return { x, y, dx: dx * 10, dy: dy * 8, flags };
      },
      show(actor) {
        if (actor) name.textContent = actor.class;
        health.value = actor ? actor.hp / actor.max : 0;
        action.textContent = actor
          ? Math.ceil(actor.hp) + " HP · " + actor.action
          : "Fallen";
      },
    };
  }
  const seats = [seat(0), seat(1)];
  invite.oncancel = () => {
    pending?.();
    pending = undefined;
  };
  invite.querySelector("form").onsubmit = invite.oncancel;
  invite.onclose = () => invite.querySelector("div").replaceChildren();
  $("help").onclick = () => {
    pause();
    $("keys").showModal();
  };
  window.addEventListener("blur", pause);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) pause();
  });
  for (const event of ["keydown", "keyup"])
    addEventListener(event, (e) => {
      if (
        event === "keydown" &&
        (e.repeat || e.ctrlKey || e.altKey || e.metaKey)
      )
        return;
      if (e.code === "Escape" && running) pause();
      if (seats.some((s) => s.key(e.code, event === "keydown")))
        e.preventDefault();
    });
  play.onclick = () => {
    if (running) pause();
    else {
      round.resume();
      running = true;
      play.textContent = "Pause";
    }
  };
  function reset() {
    pause();
    $("result").textContent = round.reset();
    play.disabled = false;
    play.textContent = "Start";
    $("again").disabled = false;
  }
  $("again").onclick = reset;
  import("./couch-battle.js")
    .then(async ({ battle }) => {
      round = await battle($("battle"), params, seats);
      reset();
      let last = performance.now();
      function draw(now) {
        const result = round.draw(
          running ? Math.min(0.1, (now - last) / 1000) : 0,
        );
        if (result && !play.disabled) {
          pause();
          play.disabled = true;
          play.textContent = "Finished";
          $("result").textContent = result;
        }
        last = now;
        requestAnimationFrame(draw);
      }
      requestAnimationFrame(draw);
    })
    .catch((error) => {
      $("result").textContent =
        "Could not load the battle. Check WebGL 2 and reload.";
      console.error(error);
    });
}
if (params.has("pad")) {
  document.body.className = "controller";
  playController(document.body, controllerEndpoint(), params.get("pad"));
} else host();
