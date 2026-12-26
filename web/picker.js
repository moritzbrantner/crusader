// Take one snapshot while play is paused. Row buttons keep the simulation id
// even when a filter removes earlier rows or two soldiers share a name.
const $ = (id) => document.getElementById(id);
const sides = ["Crusaders", "Saracens"];

export function chooseFighter(game, state, field, finish) {
  const panel = $("picker");
  const rows = JSON.parse(game.candidates()).map((entry) => {
    const actor = state.actors[entry.id];
    return { ...entry, side: sides[actor.team], kit: actor.class, actor };
  });
  const filters = [
    ["side", "All sides"],
    ["kit", "All classes"],
    ["place", "Anywhere"],
  ].map(([key, title]) => {
    const select = $(key === "place" ? "placeFilter" : key);
    select.replaceChildren(new Option(title, ""));
    for (const value of [...new Set(rows.map((row) => row[key]))].sort())
      select.add(new Option(value, value));
    select.onchange = draw;
    return { key, select };
  });
  function draw() {
    const matches = rows.filter((row) =>
      filters.every(
        ({ key, select }) => !select.value || select.value === row[key],
      ),
    );
    $("matches").textContent = matches.length
      ? matches.length + (matches.length === 1 ? " fighter" : " fighters")
      : "No fighters here. Try another location or clear filters.";
    const list = $("fighters");
    list.replaceChildren();
    list.scrollTop = 0;
    for (const { id, name, side, kit, place, distance, actor } of matches) {
      const row = document.createElement("button");
      row.dataset.side = actor.team;
      const title = document.createElement("strong");
      title.textContent = name + " · " + kit;
      const detail = document.createElement("small");
      detail.textContent =
        side +
        " · " +
        distance +
        " m from " +
        place +
        " · " +
        Math.ceil(actor.hp) +
        "/" +
        actor.max +
        " HP";
      const action = document.createElement("span");
      action.textContent = "Take over ›";
      row.append(title, detail, action);
      row.onclick = () => {
        if (game.take_over(id)) panel.close("fight");
        else $("matches").textContent = "Fighter unavailable. Choose another.";
      };
      list.append(row);
    }
  }
  $("clearFilters").onclick = () => {
    filters.forEach(({ select }) => (select.value = ""));
    draw();
  };
  $("backToView").onclick = () => panel.close();
  $("pickField").textContent = field + " · Paused";
  panel.returnValue = "";
  panel.onclose = () => finish(panel.returnValue === "fight");
  draw();
  panel.showModal();
}
