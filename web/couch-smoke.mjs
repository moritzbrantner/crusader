// Run against a local build and a local setup service. Use three independent
// browser contexts so neither phone can rely on another player's session.
import { chromium } from "playwright";
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { join } from "node:path";

const base = new URL(process.env.COUCH_URL ?? "http://127.0.0.1:8080/");
assert.equal(base.protocol, "http:");
assert.ok(["localhost", "127.0.0.1"].includes(base.hostname));
const captures = process.env.COUCH_CAPTURES;
if (captures) await mkdir(captures, { recursive: true });
async function capture(page, name) {
  if (captures) await page.screenshot({ path: join(captures, name + ".png") });
}
const browser = await chromium.launch({
  args: ["--enable-unsafe-swiftshader"],
});
try {
  const tv = await browser.newPage({ viewport: { width: 1200, height: 660 } });
  const failures = [];
  tv.on("pageerror", (error) => failures.push(error.message));
  tv.on("console", (msg) => {
    if (msg.type() === "error")
      console.error(msg.text().split("?")[0].slice(0, 200));
  });
  tv.setDefaultTimeout(60000);
  const control = tv.locator("#play");
  const seat = (n) => tv.locator('[data-player="' + n + '"]');
  async function ready() {
    await tv.locator("#play:enabled").waitFor();
    await tv
      .locator("section small")
      .first()
      .filter({ hasText: "HP" })
      .waitFor();
  }
  async function pair(n) {
    await seat(n).getByRole("button", { name: "Pair phone" }).click();
    const link = tv.locator("#invite a");
    await link.waitFor();
    assert.equal(await tv.locator("#invite canvas").count(), 1);
    const phone = await browser.newPage({
      viewport: { width: 844, height: 390 },
      hasTouch: true,
    });
    await phone.goto(await link.getAttribute("href"));
    await phone
      .getByRole("status")
      .filter({ hasText: "Player " + n })
      .waitFor();
    await seat(n).getByText("Disconnect phone").waitFor();
    assert.equal(await phone.locator(".thumbstick").count(), 2);
    assert.ok(
      await phone.evaluate(
        () =>
          document.documentElement.scrollHeight <= innerHeight &&
          !performance
            .getEntriesByType("resource")
            .some((r) => /\.wasm|couch-battle/.test(r.name)),
      ),
    );
    return phone;
  }
  await tv.goto(new URL("couch.html?mode=duel&distance=5", base).href);
  await ready();
  console.log("Duel loaded");
  const first = await pair(1);
  const second = await pair(2);
  console.log("Both controllers paired");
  await tv.bringToFront();
  await control.click();
  const guard = await second
    .getByRole("button", { name: "Guard" })
    .boundingBox();
  await second.mouse.move(
    guard.x + guard.width / 2,
    guard.y + guard.height / 2,
  );
  await second.mouse.down();
  await seat(2)
    .getByText(/HP · guard/)
    .waitFor();
  assert.match(await seat(1).locator("small").innerText(), /idle/);
  await capture(tv, "duel");
  await capture(second, "phone");
  await second.close();
  await seat(2).getByText("Reconnect phone").waitFor();
  assert.equal(await control.innerText(), "Resume");
  await control.click();
  await seat(2)
    .getByText(/HP · idle/)
    .waitFor();
  await first.close();
  await tv.goto(new URL("couch.html?mode=coop&distance=7&light=1", base).href);
  await ready();
  await control.click();
  await tv.keyboard.down("e");
  await seat(1)
    .getByText(/HP · guard/)
    .waitFor();
  assert.match(await seat(2).locator("small").innerText(), /idle/);
  await capture(tv, "coop");
  await tv.keyboard.up("e");
  await tv.locator("#again").click();
  await tv.setViewportSize({ width: 540, height: 860 });
  const rect = await seat(2).boundingBox();
  assert.ok(rect.y > 400);
  assert.deepEqual(failures, []);
  console.log(
    "Pairing, independent controls, disconnect pause, co-op and rematch passed.",
  );
} finally {
  await browser.close();
}
