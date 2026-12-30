import { expect, test, type FrameLocator, type Page } from "@playwright/test";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { resolve } from "node:path";

type Screen = Page | FrameLocator;

async function useRussian(screen: Screen) {
  await screen.getByRole("button", { name: "Switch interface to Russian" }).click();
}

async function hostRoom(page: Page, name: string): Promise<string> {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "The Hat", exact: true })).toBeVisible();
  await useRussian(page);
  await page.getByRole("group", { name: "Способ входа" }).getByRole("button", { name: "Создать комнату" }).click();
  await page.getByLabel("Ваше имя").fill(name);
  await page.getByRole("button", { name: "Создать комнату", exact: true }).last().click();
  await expect(page.getByRole("heading", { name: "Лобби", exact: true })).toBeVisible({ timeout: 10000 });
  const code = await page.locator(".invite code").textContent();
  expect(code).toMatch(/^[A-Z2-9]{6}$/);
  return code!;
}

async function joinRoom(screen: Screen, name: string, code: string) {
  await useRussian(screen);
  await screen.getByLabel("Ваше имя").fill(name);
  await screen.getByLabel("Код комнаты", { exact: true }).fill(code);
  await screen.getByLabel("Код комнаты", { exact: true }).press("Enter");
  await expect(screen.getByRole("heading", { name: "Лобби", exact: true })).toBeVisible();
}

async function round(screen: Screen, number: number) {
  await expect(screen.getByText(new RegExp("Раунд " + number + "$"))).toBeVisible();
}

test("три игрока проводят круг через интерфейс, включая узкий iframe, паузу и восстановление", async ({ page, browser }) => {
  test.setTimeout(90_000);
  const code = await hostRoom(page, "Ирина");
  const app = page.url();
  const board = createServer((_request, response) => {
    response.setHeader("Content-Type", "text/html; charset=utf-8");
    response.end(`<iframe title="The Hat" sandbox="allow-scripts allow-same-origin"
      style="width: 340px; height: 740px; border: 0" src="${app}"></iframe>`);
  });
  const firstContext = await browser.newContext();
  const secondContext = await browser.newContext();
  try {
    const listening = once(board, "listening");
    board.listen(0, "127.0.0.1");
    await listening;
    const first = await firstContext.newPage();
    const outer = await secondContext.newPage();
    await first.goto(app);
    await outer.goto(`http://127.0.0.1:${(board.address() as AddressInfo).port}/`);
    const embedded = outer.frameLocator("iframe");
    await joinRoom(first, "Егор", code);
    await joinRoom(embedded, "Анна", code);
    await expect(embedded.getByRole("button", { name: "Начать игру", exact: true })).toHaveCount(0);
    await expect(page.getByText("Анна", { exact: true })).toBeVisible();

    await page.getByLabel("Я тоже играю").check();
    await page.getByLabel("Раунд, сек.").fill("15");
    await page.getByLabel("Размер шляпы").fill("10");
    const circles = page.getByRole("combobox", { name: "Круги" });
    await expect(circles).toHaveText("Все пары");
    await circles.press("ArrowDown");
    await expect(page.getByRole("listbox", { name: "Круги" })).toBeVisible();
    await circles.press("Escape");
    await expect(page.getByRole("listbox", { name: "Круги" })).toBeHidden();
    await circles.press("ArrowDown");
    await circles.press("ArrowDown");
    await circles.press("Enter");
    await expect(circles).toHaveText("1");
    await page.getByRole("button", { name: "Сохранить настройки" }).click();
    await expect(page.getByText("Настройки сохранены.")).toBeVisible();

    await page.getByRole("button", { name: "Начать игру" }).click();

    await round(first, 1);
    await expect(first.getByText("Вы отгадываете", { exact: true })).toBeVisible();
    await expect(embedded.getByText("Вы наблюдаете", { exact: true })).toBeVisible();
    await page.getByRole("button", { name: "Готов", exact: true }).click();
    await expect(page.getByText("Приготовьтесь", { exact: true })).toBeVisible();
    await expect(page.getByTestId("current-word")).toHaveCount(0);
    await expect(page.getByTestId("current-word")).toBeVisible();
    const currentWord = await page.getByTestId("current-word").textContent();
    await page.getByRole("button", { name: "Переключить интерфейс на английский" }).click();
    await expect(page.getByRole("button", { name: "Guessed", exact: true })).toBeVisible();
    await expect(page.getByTestId("current-word")).toHaveText(currentWord!);
    await useRussian(page);
    await expect(first.getByTestId("current-word")).toHaveCount(0);
    await expect(embedded.getByTestId("current-word")).toHaveCount(0);
    await page.getByRole("button", { name: "Отгадано", exact: true }).click();
    await expect(page.getByText("Отгадано 1 из 2")).toBeVisible();

    await first.reload();
    await expect(first.getByText("Вы отгадываете", { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: "Продолжить раунд" })).toBeEnabled();
    await expect(page.getByText("Пауза из-за отключения игрока.")).toBeVisible();
    const remaining = await page.getByRole("timer").textContent();
    await expect(page.getByRole("timer")).toHaveText(remaining!);
    await page.getByRole("button", { name: "Продолжить раунд" }).click();
    await page.getByRole("button", { name: "Провал", exact: true }).click();
    await expect(first.getByText("Объясняющий или ведущий подтверждает результаты.")).toBeVisible();
    await expect(first.locator(".review-list")).toHaveCount(0);
    await page.locator(".review-list input").last().check();
    await page.getByRole("button", { name: "Подтвердить результаты" }).click();

    await round(first, 2);
    await first.getByRole("button", { name: "Готов", exact: true }).click();
    await expect(first.getByTestId("current-word")).toBeVisible();
    await expect(page.getByTestId("current-word")).toHaveCount(0);
    await first.getByRole("button", { name: "Провал", exact: true }).click();
    await page.getByRole("button", { name: "Подтвердить результаты" }).click();

    await round(embedded, 3);
    await embedded.getByRole("button", { name: "Готов", exact: true }).click();
    await expect(embedded.getByTestId("current-word")).toBeVisible();
    await expect(page.getByTestId("current-word")).toHaveCount(0);
    const noOverflow = await embedded.locator(".game-app").evaluate((root) => (
      root.scrollWidth <= root.ownerDocument.documentElement.clientWidth
    ));
    expect(noOverflow).toBe(true);

    await embedded.getByRole("button", { name: "Провал", exact: true }).click();
    await embedded.getByRole("button", { name: "Подтвердить результаты" }).click();
    for (const screen of [page, first, embedded]) {
      await expect(screen.getByRole("heading", { name: "Итоги партии", exact: true })).toBeVisible();
      await expect(screen.locator(".report-list > li").first()).toBeVisible();
    }
    await embedded.getByRole("button", { name: "Отгаданные", exact: true }).click();
    await expect(embedded.locator(".report-list > li")).toHaveCount(2);
    await expect(first.getByRole("button", { name: "Вернуться в лобби" })).toHaveCount(0);
    await page.getByRole("button", { name: "Вернуться в лобби" }).click();
    await expect(embedded.getByRole("heading", { name: "Лобби", exact: true })).toBeVisible();
    await expect(embedded.locator(".invite code")).toHaveText(code);
  } finally {
    board.close();
    await Promise.all([firstContext.close(), secondContext.close()]);
  }
});

test("ручное восстановление работает, когда хранилище вкладки недоступно", async ({ page, browser }) => {
  const code = await hostRoom(page, "Маша");
  await page.getByText("Меню комнаты", { exact: true }).click();
  await page.getByText("Данные восстановления", { exact: true }).click();
  const credentials = await page.getByLabel("Секретные данные восстановления").inputValue();
  const context = await browser.newContext();
  try {
    await context.addInitScript(() => Object.defineProperty(window, "sessionStorage", {
      get() { throw new DOMException("Storage disabled", "SecurityError"); },
    }));
    const other = await context.newPage();
    await other.goto(page.url());
    await useRussian(other);
    await other.getByRole("button", { name: "Есть данные восстановления" }).click();
    await other.getByLabel("Данные восстановления").fill(credentials);
    await other.getByRole("button", { name: "Восстановить подключение" }).click();
    await expect(other.locator(".invite code")).toHaveText(code);
    await expect(other.getByText(/Хранилище вкладки недоступно/)).toBeVisible();
    await expect(page.getByRole("button", { name: "Продолжить здесь" })).toBeVisible();
    await expect(other.getByRole("heading", { name: "Лобби", exact: true })).toBeVisible();
  } finally {
    await context.close();
  }
});

test("данные восстановления видны только при длительном обрыве и скрываются после восстановления", async ({ page, context }) => {
  test.setTimeout(45_000);
  await context.addInitScript(() => {
    Object.defineProperty(window, "sessionStorage", {
      get() { throw new DOMException("Storage disabled", "SecurityError"); },
    });
    const NativeWebSocket = window.WebSocket;
    let current: WebSocket | undefined;
    let blockReconnect = false;
    window.WebSocket = class extends NativeWebSocket {
      constructor(url: string | URL, protocols?: string | string[]) {
        if (blockReconnect) throw new DOMException("Connection unavailable", "NetworkError");
        super(url, protocols);
        current = this;
      }
    };
    Object.assign(window, {
      disconnectGameSocket(block: boolean) {
        blockReconnect = block;
        current?.close(4000);
      },
      allowGameSocket() { blockReconnect = false; },
    });
  });
  type NetworkControls = { disconnectGameSocket: (block: boolean) => void; allowGameSocket: () => void };
  const code = await hostRoom(page, "Ведущая");
  const player = await context.newPage();
  await player.goto(page.url());
  await player.getByRole("button", { name: "Переключить интерфейс на английский" }).click();
  await player.getByLabel("Your name").fill("Player");
  await player.getByLabel("Room code", { exact: true }).fill(code);
  await player.getByRole("button", { name: "Join room", exact: true }).click();
  await expect(player.locator(".invite code")).toHaveText(code);

  const connection = page.locator(".connection");
  const details = page.locator(".recovery-panel");
  await page.evaluate(() => (window as unknown as NetworkControls).disconnectGameSocket(false));
  await expect(connection).toHaveText("Переподключение");
  await expect(details).toHaveCount(0);
  await expect(connection).toHaveText("В сети");
  await expect(details).toHaveCount(0);

  const original = await page.evaluate(() => document.querySelector<HTMLTextAreaElement>(".room-menu textarea")!.value);
  const playerOriginal = await player.evaluate(() => document.querySelector<HTMLTextAreaElement>(".room-menu textarea")!.value);
  expect(Boolean(original && playerOriginal && original !== playerOriginal)).toBe(true);
  await Promise.all([page, player].map((screen) =>
    screen.evaluate(() => (window as unknown as NetworkControls).disconnectGameSocket(true))
  ));
  await expect(connection).toHaveText("Переподключение");
  await expect(details).toHaveCount(0);
  await expect(details.getByRole("heading", { name: "Соединение потеряно" })).toBeVisible({ timeout: 10_000 });
  const playerDetails = player.locator(".recovery-panel");
  await expect(playerDetails.getByRole("heading", { name: "Connection lost" })).toBeVisible({ timeout: 10_000 });
  expect(await details.locator("textarea").inputValue() === original).toBe(true);
  expect(await playerDetails.locator("textarea").inputValue() === playerOriginal).toBe(true);

  await Promise.all([page, player].map((screen) =>
    screen.evaluate(() => (window as unknown as NetworkControls).allowGameSocket())
  ));
  await expect(connection).toHaveText("В сети", { timeout: 12_000 });
  await expect(player.locator(".connection")).toHaveText("Online", { timeout: 12_000 });
  await expect(details).toHaveCount(0);
  await expect(playerDetails).toHaveCount(0);
  await expect(page.locator(".invite code")).toHaveText(code);
  await expect(player.locator(".invite code")).toHaveText(code);
});

test("английский по умолчанию, выбор языка сохраняется и переводит ошибки", async ({ page }) => {
  await page.goto("/");
  await expect(page).toHaveTitle("The Hat");
  await expect(page.locator("header .brand")).toHaveText("The Hat");
  await expect(page.getByRole("heading", { name: "The Hat", exact: true })).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(page.getByRole("button", { name: "Join room", exact: true })).toBeEnabled();
  await page.getByRole("button", { name: "Join room", exact: true }).click();
  await expect(page.getByRole("alert")).toHaveText("Enter a name with 1–40 characters.");
  await useRussian(page);
  await expect(page.getByRole("alert")).toHaveText("Введите имя от 1 до 40 символов.");
  await expect(page.locator("html")).toHaveAttribute("lang", "ru");
  await page.getByLabel("Ваше имя").fill("Taylor");
  await page.getByRole("button", { name: "Переключить интерфейс на английский" }).click();
  await expect(page.getByLabel("Your name")).toHaveValue("Taylor");
  await useRussian(page);
  await page.reload();
  await expect(page.getByRole("button", { name: "Войти в комнату", exact: true })).toBeEnabled();
  await expect(page.locator("html")).toHaveAttribute("lang", "ru");
});

test("двое игроков заканчивают партию под управлением ведущего-наблюдателя", async ({ page, browser }) => {
  test.setTimeout(60_000);
  const code = await hostRoom(page, "Ведущий");
  const contexts = await Promise.all([browser.newContext(), browser.newContext()]);
  try {
    const [first, second] = await Promise.all(contexts.map((context) => context.newPage()));
    const url = page.url();
    await Promise.all([first.goto(url), second.goto(url)]);
    await joinRoom(first, "Лена", code);
    await joinRoom(second, "Дима", code);
    await page.getByRole("button", { name: "Начать игру" }).click();
    for (const [explainer, guesser] of [[first, second], [second, first]]) {
      await explainer.getByRole("button", { name: "Готов", exact: true }).click();
      await expect(page.getByTestId("current-word")).toBeVisible();
      await expect(page.getByTestId("current-word")).toHaveText((await explainer.getByTestId("current-word").textContent())!);
      await expect(page.getByRole("button", { name: "Отгадано", exact: true })).toHaveCount(0);
      await expect(guesser.getByTestId("current-word")).toHaveCount(0);
      await explainer.getByRole("button", { name: "Провал", exact: true }).click();
      await page.getByRole("button", { name: "Подтвердить результаты" }).click();
    }
    await expect(page.getByRole("heading", { name: "Итоги партии", exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Итоговый счёт", exact: true })).toBeVisible();
    await expect(page.locator(".score-list > li")).toHaveCount(2);
  } finally {
    await Promise.all(contexts.map((context) => context.close()));
  }
});

test("встроенный словарь, Taboo и смена режима между кругами сохраняют очки и приватность", async ({ page, browser }) => {
  test.setTimeout(75_000);
  const { cards }: { cards: {
    word: string;
    level: string;
    kind: string;
    topics: string[];
    taboo_words?: string[];
    definition_en?: string;
  }[] } = JSON.parse(readFileSync(resolve(__dirname, "../../../assets/dictionaries/pilot.json"), "utf8"));
  const hatSize = 10;
  const tabooCards = cards.filter((card) =>
    ["A1", "A2"].includes(card.level) && (card.taboo_words?.length ?? 0) >= 3
  );
  const foodIdioms = cards.filter((card) =>
    card.level === "B1" && card.kind === "idiom" && card.topics.includes("food")
  );
  const code = await hostRoom(page, "Ведущая");
  const contexts = await Promise.all(Array.from({ length: 3 }, () => browser.newContext()));
  try {
    const players = await Promise.all(contexts.map((context) => context.newPage()));
    await Promise.all(players.map((player) => player.goto(page.url())));
    for (const [index, player] of players.entries()) await joinRoom(player, "Игрок " + (index + 1), code);

    const editor = page.locator(".settings-editor");
    await expect(editor.getByText("Встроенный словарь", { exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Карточки преподавателя" })).toHaveCount(0);
    const mode = editor.getByRole("combobox", { name: "Режим", exact: true });
    await mode.click();
    await editor.getByRole("option", { name: "Taboo", exact: true }).click();
    await expect(mode).toHaveText("Taboo");
    await editor.getByLabel("Раунд, сек.").fill("15");
    await editor.getByLabel("Размер шляпы").fill(String(hatSize));
    for (const level of ["B1", "B2", "C1", "C2"]) await editor.getByLabel(level, { exact: true }).uncheck();
    await editor.getByRole("button", { name: "Сохранить настройки" }).click();
    await expect(page.getByText(`Подходящих карточек: ${tabooCards.length}`, { exact: true })).toBeVisible();
    if (tabooCards.length < hatSize) {
      await page.getByLabel("Начать с меньшим набором").check();
    }
    await page.getByRole("button", { name: "Начать игру", exact: true }).click();

    for (const [index, explainer] of players.entries()) {
      await round(explainer, index + 1);
      await explainer.getByRole("button", { name: "Готов", exact: true }).click();
      const currentWord = explainer.getByTestId("current-word");
      await expect(currentWord).toBeVisible();
      const word = await currentWord.textContent();
      const card = tabooCards.find((entry) => entry.word === word);
      expect(card).toBeDefined();
      await expect(explainer.locator(".taboo-list > li")).toHaveText(card!.taboo_words!);
      if (index === 0) {
        const guesser = players[1];
        await expect(guesser.getByTestId("current-word")).toHaveCount(0);
        await expect(guesser.locator(".taboo-list")).toHaveCount(0);
        await expect(explainer.getByRole("button", { name: "Справка о слове" })).toHaveCount(0);
        await page.getByRole("button", { name: "Справка о слове" }).click();
        const notes = page.getByRole("dialog", { name: "Справка о слове" });
        await expect(notes.getByText("Определение", { exact: true })).toBeVisible();
        await notes.getByRole("button", { name: "Закрыть" }).click();
        await explainer.getByRole("button", { name: "Отгадано", exact: true }).click();
        await expect(explainer.getByText("Отгадано 1 из 2")).toBeVisible();
      }
      await explainer.getByRole("button", { name: "Провал", exact: true }).click();
      await page.getByRole("button", { name: "Подтвердить результаты" }).click();
    }

    await expect(page.getByRole("heading", { name: "Перерыв между кругами" })).toBeVisible();
    await editor.getByText("Настройки партии", { exact: true }).click();
    await mode.click();
    await editor.getByRole("option", { name: "Idioms", exact: true }).click();
    for (const level of ["A1", "A2"]) await editor.getByLabel(level, { exact: true }).uncheck();
    await editor.getByLabel("B1", { exact: true }).check();
    await editor.getByText(/^Темы/).click();
    await editor.getByLabel("Еда и готовка", { exact: true }).check();
    await editor.getByRole("button", { name: "Сохранить настройки" }).click();
    await expect(page.getByText(`Подходящих карточек: ${foodIdioms.length}`, { exact: true })).toBeVisible();
    if (foodIdioms.length < hatSize) {
      await page.getByLabel("Продолжить с меньшим набором, если слов не хватит").check();
    }
    await page.getByRole("button", { name: "Начать следующий круг" }).click();

    await players[0].getByRole("button", { name: "Готов", exact: true }).click();
    const currentIdiom = players[0].getByTestId("current-word");
    await expect(currentIdiom).toBeVisible();
    const idiomText = (await currentIdiom.textContent())!;
    const idiomCard = foodIdioms.find((card) => card.word === idiomText);
    expect(idiomCard?.definition_en).toBeTruthy();
    await expect(players[0].locator(".taboo-list")).toHaveCount(0);
    await players[0].getByRole("button", { name: "Провал", exact: true }).click();
    await page.getByRole("button", { name: "Подтвердить результаты" }).click();
    await page.getByRole("button", { name: "Завершить партию" }).click();
    await page.getByRole("button", { name: "Подтвердить", exact: true }).click();
    await expect(page.getByRole("heading", { name: "Итоги партии" })).toBeVisible();
    await expect(page.locator(".score-list > li").filter({ hasText: "Игрок 1" }).locator("strong")).toHaveText("1");
    const idiomButton = page.getByRole("button", { name: idiomText });
    const idiom = page.locator(".report-list > li").filter({ has: idiomButton });
    await idiom.getByRole("button").click();
    await expect(idiom.getByText(idiomCard!.definition_en!, { exact: true })).toBeVisible();
  } finally {
    await Promise.all(contexts.map((context) => context.close()));
  }
});

test("iframe принимает разные размеры без перезагрузки, основные элементы раунда остаются видны", async ({ page, browser, baseURL }) => {
  test.setTimeout(65_000);
  const board = createServer((_request, response) => {
    response.setHeader("Content-Type", "text/html; charset=utf-8");
    response.end(`<iframe title="The Hat" sandbox="allow-scripts allow-same-origin"
      style="width: 1000px; height: 600px; border: 0" src="${baseURL}"></iframe>`);
  });
  const guestContext = await browser.newContext();
  try {
    const listening = once(board, "listening");
    board.listen(0, "127.0.0.1");
    await listening;
    await page.goto(`http://127.0.0.1:${(board.address() as AddressInfo).port}/`);

    const frame = page.frameLocator("iframe");
    const iframe = page.locator("iframe");
    const sizes = [[1000, 600], [800, 500], [600, 400]];
    async function resize(width: number, height: number) {
      await iframe.evaluate((element, size) => {
        element.style.width = size.width + "px";
        element.style.height = size.height + "px";
      }, { width, height });
      await expect.poll(() => frame.locator("body").evaluate(() => [innerWidth, innerHeight]))
        .toEqual([width, height]);
    }
    async function fits(locator: ReturnType<FrameLocator["locator"]>) {
      await expect(locator).toBeVisible();
      await expect(locator).toBeInViewport({ ratio: .98 });
      await expect.poll(() => locator.evaluate((element) => {
        const rect = element.getBoundingClientRect();
        return rect.top >= -1 && rect.left >= -1
          && rect.bottom <= innerHeight + 1 && rect.right <= innerWidth + 1;
      })).toBe(true);
    }
    async function noPageScroll() {
      await expect.poll(() => frame.locator(".game-main").evaluate((element) => ({
        mainVerticalOverflow: Math.max(0, element.scrollHeight - element.clientHeight - 1),
        mainHorizontalOverflow: Math.max(0, element.scrollWidth - element.clientWidth - 1),
        documentVerticalOverflow: Math.max(0, document.documentElement.scrollHeight - innerHeight - 1),
      }))).toEqual({ mainVerticalOverflow: 0, mainHorizontalOverflow: 0, documentVerticalOverflow: 0 });
    }

    await expect(frame.locator(".game-app")).toHaveClass(/is-embedded/);
    const signIn = frame.getByRole("group", { name: "Sign-in options" });
    const artwork = frame.locator(".landing-art");
    const originalArtwork = await artwork.boundingBox();
    const originalName = await frame.getByLabel("Your name").boundingBox();
    const originalSubmit = await frame.getByRole("button", { name: "Join room", exact: true }).boundingBox();
    expect(originalArtwork).not.toBeNull();
    await signIn.getByRole("button", { name: "Create a room" }).click();
    await expect(frame.getByLabel("Room code", { exact: true })).toBeHidden();
    expect(await artwork.boundingBox()).toEqual(originalArtwork);
    expect(await frame.getByLabel("Your name").boundingBox()).toEqual(originalName);
    expect(await frame.getByRole("button", { name: "Create room", exact: true }).boundingBox()).toEqual(originalSubmit);

    const rules = frame.getByRole("button", { name: "How to play" });
    await rules.click();
    const dialog = frame.getByRole("dialog", { name: "How to play" });
    await expect(dialog.getByRole("heading", { name: "Clues and modes" })).toBeVisible();
    expect(await artwork.boundingBox()).toEqual(originalArtwork);
    await dialog.getByRole("button", { name: "Close" }).press("Escape");
    await expect(dialog).toBeHidden();
    await expect(rules).toBeFocused();

    for (const [width, height] of sizes) {
      await resize(width, height);
      await fits(frame.getByRole("button", { name: "Create room", exact: true }));
      await noPageScroll();
    }
    await expect(artwork).toBeHidden();
    await rules.click();
    await fits(dialog.getByRole("button", { name: "Close" }));
    await expect.poll(() => dialog.locator(".dialog-content").evaluate((element) =>
      element.scrollHeight > element.clientHeight
    )).toBe(true);
    await dialog.getByRole("button", { name: "Close" }).click();
    await expect(dialog).toBeHidden();
    await frame.getByLabel("Your name").fill("Host");
    await frame.getByRole("button", { name: "Create room", exact: true }).click();
    const code = await frame.locator(".invite code").textContent();
    const guest = await guestContext.newPage();
    await guest.goto(baseURL!);
    await guest.getByLabel("Your name").fill("Guest");
    await guest.getByLabel("Room code", { exact: true }).fill(code!);
    await guest.getByRole("button", { name: "Join room", exact: true }).click();
    await expect(frame.getByText("Guest", { exact: true })).toBeVisible();

    const start = frame.getByRole("button", { name: "Start game", exact: true });
    const startPosition = await start.boundingBox();
    const settings = frame.locator(".settings-editor");
    await settings.getByText(/^Topics/).click();
    await expect.poll(() => frame.locator(".lobby-config").evaluate((element) =>
      element.scrollHeight > element.clientHeight
    )).toBe(true);
    expect(await start.boundingBox()).toEqual(startPosition);
    await settings.getByText(/^Topics/).click();
    await frame.getByLabel("I’m playing too").check();
    const mode = settings.getByRole("combobox", { name: "Mode" });
    await mode.click();
    await settings.getByRole("option", { name: "Taboo", exact: true }).click();
    await settings.getByLabel("Round length (sec)").fill("60");
    await settings.getByLabel("Hat size").fill("10");
    await settings.getByRole("button", { name: "Save settings" }).click();
    await fits(start);
    await noPageScroll();
    await start.click();

    const ready = frame.getByRole("button", { name: "Ready", exact: true });
    await fits(ready);
    await ready.click();
    const word = frame.getByTestId("current-word");
    await expect(word).toBeVisible();
    const currentWord = await word.textContent();
    for (const [width, height] of sizes) {
      await resize(width, height);
      await fits(frame.getByRole("timer"));
      await fits(word);
      await expect(word).toHaveText(currentWord!);
      await fits(frame.getByRole("button", { name: "Guessed", exact: true }));
      await fits(frame.getByRole("button", { name: "Failed", exact: true }));
      await noPageScroll();
    }

    const wordPosition = await word.boundingBox();
    await settings.getByText("Game settings", { exact: true }).click();
    await settings.getByText(/^Topics/).click();
    expect(await word.boundingBox()).toEqual(wordPosition);
    await fits(frame.getByRole("timer"));
    await fits(frame.getByRole("button", { name: "Guessed", exact: true }));
    await fits(frame.getByRole("button", { name: "Failed", exact: true }));

    await frame.getByRole("button", { name: "Guessed", exact: true }).click();
    await frame.getByRole("button", { name: "Failed", exact: true }).click();
    const confirm = frame.getByRole("button", { name: "Confirm results" });
    await fits(confirm);
    await confirm.click();

    await guest.getByRole("button", { name: "Ready", exact: true }).click();
    await expect(guest.getByTestId("current-word")).toBeVisible();
    await guest.getByRole("button", { name: "Failed", exact: true }).click();
    await fits(confirm);
    await confirm.click();

    for (const [width, height] of sizes) {
      await resize(width, height);
      await fits(frame.getByRole("heading", { name: "Final scores" }));
      await fits(frame.getByRole("heading", { name: "Words played" }));
      await fits(frame.getByRole("button", { name: "Back to lobby" }));
      await noPageScroll();
    }
    await expect(guest.locator(".game-app")).not.toHaveClass(/is-embedded/);
  } finally {
    board.close();
    await guestContext.close();
  }
});
