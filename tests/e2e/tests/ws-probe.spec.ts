import { expect, test } from "@playwright/test";
import { once } from "node:events";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";

test("вкладка и встроенный iframe в независимых контекстах обмениваются сообщениями", async ({ page, browser }) => {
  await page.goto("/probe");
  const appUrl = page.url();
  const board = createServer((_request, response) => {
    response.setHeader("Content-Type", "text/html; charset=utf-8");
    response.end(`<iframe title="English Hat" sandbox="allow-scripts allow-same-origin" src="${appUrl}"></iframe>`);
  });
  const context = await browser.newContext();
  try {
    const listening = once(board, "listening");
    board.listen(0, "127.0.0.1");
    await listening;
    const { port } = board.address() as AddressInfo;
    const peer = await context.newPage();
    await peer.goto(`http://127.0.0.1:${port}/`);
    const embedded = peer.frameLocator("iframe");
    await expect(page).toHaveTitle("English Hat");
    await expect(page.locator("#connection-status")).toHaveText("Подключено");
    await expect(embedded.locator("#connection-status")).toHaveText("Подключено");

    const message = "<b>Проверка двух клиентов</b>";
    await page.getByLabel("Тестовое сообщение").fill(message);
    await page.getByRole("button", { name: "Отправить" }).click();
    await expect(page.locator("#echo-result")).toHaveText(message);
    await expect(embedded.locator("#echo-result")).toHaveText(message);

    await peer.reload();
    await expect(embedded.locator("#connection-status")).toHaveText("Подключено");
    await expect(embedded.locator("#storage-status")).toHaveText("Доступно");
    await expect(embedded.locator("#echo-result")).toHaveText(message);
    await embedded.getByLabel("Тестовое сообщение").fill("Ответ второго клиента");
    await embedded.getByRole("button", { name: "Отправить" }).click();
    await expect(page.locator("#echo-result")).toHaveText("Ответ второго клиента");
  } finally {
    board.close();
    await context.close();
  }
});

test("разрыв соединения запускает автоматическое переподключение", async ({ page }) => {
  await page.addInitScript(() => {
    const NativeWebSocket = window.WebSocket;
    window.WebSocket = class extends NativeWebSocket {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols);
        if (new URL(url).pathname === "/ws/echo") {
          window.addEventListener("test:disconnect", () => this.close(), { once: true });
        }
      }
    };
  });
  await page.goto("/probe");
  const status = page.locator("#connection-status");
  await expect(status).toHaveText("Подключено");
  await page.evaluate(() => window.dispatchEvent(new Event("test:disconnect")));
  await expect(status).toHaveText("Связь прервана. Переподключение…");
  await expect(status).toHaveText("Подключено");
});

test("WebSocket отклоняет подключение с посторонним Origin", async ({ request }) => {
  const response = await request.get("/ws/echo", {
    headers: {
      Connection: "Upgrade",
      Upgrade: "websocket",
      Origin: "https://other.example",
      "Sec-WebSocket-Version": "13",
      "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
    },
  });
  expect(response.status()).toBe(403);
});
