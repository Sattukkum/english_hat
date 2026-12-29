import { expect, test, type Browser, type BrowserContext, type Page } from "@playwright/test";

type Payload = Record<string, unknown>;

type Event = {
  type: string;
  request_id?: string;
  revision?: number;
  applied_revision?: number;
  code?: string;
  payload?: Payload;
};

type Snapshot = Event & {
  revision: number;
  payload: {
    phase: string;
    session: { teacher_id: string; members: { id: string; name: string; connected: boolean }[] };
    self: { id: string; is_teacher: boolean; role: string };
    game: {
      id: string;
      round_info: { id: string; explainer_id: string; remaining_ms: number; review_version: number };
      scores: Record<string, number>;
      report_available?: boolean;
    };
    private?: {
      current_card?: { word: string; attempt_id: string };
      review_attempts?: { word: string; attempt_id: string; guessed: boolean }[];
    };
  };
};

declare global {
  interface Window {
    hatSocket: WebSocket;
    hatEvents: Event[];
  }
}

class Peer {
  private serial = 0;

  private constructor(readonly context: BrowserContext, private readonly page: Page, private readonly label: string) {}

  static async open(browser: Browser, app: string, label: string): Promise<Peer> {
    const context = await browser.newContext();
    try {
      const page = await context.newPage();
      await page.goto(app);
      await page.evaluate(async () => {
        window.hatEvents = [];
        const socket = new WebSocket(new URL("/ws", location.href.replace(/^http/, "ws")));
        window.hatSocket = socket;
        socket.addEventListener("message", (event) => window.hatEvents.push(JSON.parse(event.data)));
        await new Promise<void>((resolve, reject) => {
          socket.addEventListener("open", () => resolve(), { once: true });
          socket.addEventListener("error", () => reject(new Error("WebSocket connect failed")), { once: true });
        });
      });
      return new Peer(context, page, label);
    } catch (error) {
      await context.close();
      throw error;
    }
  }

  nextId(): string {
    return this.label + "-" + ++this.serial;
  }

  async send(type: string, payload: Payload = {}, id = this.nextId(), version = 1): Promise<string> {
    await this.page.evaluate((body) => window.hatSocket.send(JSON.stringify(body)), {
      v: version, type, request_id: id, payload,
    });
    return id;
  }

  async event(type: string, id: string): Promise<Event> {
    const handle = await this.page.waitForFunction(
      ({ type, id }) => window.hatEvents.find((event) => event.type === type && event.request_id === id),
      { type, id },
      { timeout: 5000 },
    );
    return handle.jsonValue() as Promise<Event>;
  }

  async request(type: string, payload: Payload = {}, response = "ack"): Promise<Event> {
    return this.event(response, await this.send(type, payload));
  }

  async state(phase: string, after = 0): Promise<Snapshot> {
    const handle = await this.page.waitForFunction(
      ({ phase, after }) => window.hatEvents.find(
        (event) => event.type === "snapshot" && (event.revision ?? 0) > after && event.payload?.phase === phase,
      ),
      { phase, after },
      { timeout: 8000 },
    );
    return handle.jsonValue() as Promise<Snapshot>;
  }

  async waitForClosed() {
    await this.page.waitForFunction(() => window.hatSocket.readyState === WebSocket.CLOSED);
  }

  async closeSocket() {
    await this.page.evaluate(() => window.hatSocket.close());
    await this.waitForClosed();
  }

  async rawEvents(): Promise<Event[]> {
    return this.page.evaluate(() => window.hatEvents);
  }
}

function roundKey(state: Snapshot) {
  return { game_id: state.payload.game.id, round_id: state.payload.game.round_info.id };
}

async function welcome(peer: Peer, type: string, payload: Payload): Promise<Payload> {
  const event = await peer.request(type, payload, "session_welcome");
  if (!event.payload) throw new Error("Ответ не содержит параметров подключения");
  return event.payload;
}

test("два игрока завершают партию, а сервер сохраняет роли и состояние при переподключении", async ({ browser, baseURL, request }) => {
  test.setTimeout(60_000);
  const peers: Peer[] = [];
  async function open(label: string) {
    const peer = await Peer.open(browser, baseURL!, label);
    peers.push(peer);
    return peer;
  }

  try {
    const [teacher, first, second] = await Promise.all([open("teacher"), open("first"), open("second")]);
    const created = await welcome(teacher, "create_session", { name: "Teacher" });
    expect(created.code).toMatch(/^[A-Z2-9]{6}$/);
    expect(typeof created.recovery_token === "string" && /^[A-Za-z0-9_-]{43}$/.test(created.recovery_token)).toBe(true);
    expect((await teacher.state("lobby")).payload.settings).toMatchObject({
      source: "built_in", include_unleveled: false,
    });

    expect((await first.event("error", await first.send("sync", {}, first.nextId(), 2))).code).toBe("UNSUPPORTED_VERSION");
    const joinedFirst = await welcome(first, "join_session", { name: "First", code: created.code });
    const joinedSecond = await welcome(second, "join_session", { name: "Second", code: created.code });
    expect(joinedSecond.session_id).toBe(created.session_id);

    const candidates = ["Secret apricot", "Secret willow", "Secret pebble"];
    await teacher.request("upsert_custom_cards", {
      replace: true, cards: candidates.map((word) => ({ word })),
    });
    await teacher.request("update_settings", { settings: {
      duration_sec: 15, hat_size: 10, return_unmatched: true, refill_on_empty: true, circles: "all_pairs",
      source: "custom",
    } });
    const smaller = await teacher.request("start_game", { allow_smaller_hat: false }, "error");
    expect(smaller.code).toBe("SMALLER_HAT");
    await teacher.request("start_game", { allow_smaller_hat: true });

    const waiting = await first.state("awaiting_ready");
    const key = roundKey(waiting);
    expect(waiting.payload.game.round_info.explainer_id).toBe(joinedFirst.participant_id);
    expect((await second.request("ready", key, "error")).code).toBe("UNAUTHORIZED");
    await first.request("ready", key);
    const countdown = await second.state("countdown");
    expect(countdown.payload.private).toBeUndefined();

    const started = await first.state("active", countdown.revision);
    const firstCard = started.payload.private?.current_card;
    expect(firstCard).toBeDefined();
    expect(firstCard).not.toHaveProperty("details");
    const teacherCard = (await teacher.state("active", countdown.revision)).payload.private?.current_card;
    expect(teacherCard).toMatchObject(firstCard!);
    expect(teacherCard).toHaveProperty("details.definition_en", null);
    const guesserStart = await second.state("active", countdown.revision);
    expect(guesserStart.payload.self.role).toBe("guesser");
    expect(guesserStart.payload.private).toBeUndefined();
    expect((await second.request("word_guessed", { ...key, attempt_id: firstCard?.attempt_id }, "error")).code)
      .toBe("UNAUTHORIZED");
    expect((await second.request("get_report", { game_id: key.game_id, offset: 0 }, "error")).code)
      .toBe("INVALID_PHASE");

    const attempt = { ...key, attempt_id: firstCard?.attempt_id };
    const repeated = first.nextId();
    const ack = await first.event("ack", await first.send("word_guessed", attempt, repeated));
    await first.send("word_guessed", attempt, repeated);
    await expect.poll(async () => (await first.rawEvents()).filter(
      (event) => event.type === "ack" && event.request_id === repeated && event.applied_revision === ack.applied_revision,
    ).length).toBe(2);
    await first.send("round_failed", attempt, repeated);
    expect((await first.event("error", repeated)).code).toBe("REQUEST_ID_REUSED");
    const active = await first.state("active", started.revision);
    const nextCard = active.payload.private?.current_card;
    expect(nextCard?.attempt_id).not.toBe(firstCard?.attempt_id);

    const late = await open("late");
    const joinedLate = await welcome(late, "join_session", { code: created.code, name: "Late" });
    const observing = await late.state("active");
    expect(observing.payload.self.role).toBe("observer");
    expect(observing.payload.private).toBeUndefined();

    const replacement = await open("replacement");
    const credentials = {
      session_id: joinedSecond.session_id,
      participant_id: joinedSecond.participant_id,
      recovery_token: joinedSecond.recovery_token,
    };
    expect((await replacement.request("resume_session", { ...credentials, recovery_token: "x".repeat(43) }, "error")).code)
      .toBe("RECOVERY_FAILED");
    const resumed = await welcome(replacement, "resume_session", credentials);
    expect(resumed.participant_id).toBe(joinedSecond.participant_id);
    expect("recovery_token" in resumed).toBe(false);
    await second.waitForClosed();
    const stillActive = await replacement.state("active");
    expect(stillActive.payload.session.members.filter((member) => member.id === joinedSecond.participant_id))
      .toEqual([{ id: joinedSecond.participant_id, name: "Second", connected: true }]);
    expect(stillActive.payload.private).toBeUndefined();

    await replacement.closeSocket();
    const paused = await teacher.state("paused", stillActive.revision);
    expect(paused.payload.private?.current_card).toMatchObject(nextCard!);
    expect(paused.payload.game.round_info.remaining_ms).toBeGreaterThan(0);
    expect((await teacher.request("resume_round", key, "error")).code).toBe("PAIR_OFFLINE");

    const restored = await open("restored");
    await welcome(restored, "resume_session", credentials);
    const waitingResume = await restored.state("paused", paused.revision);
    await teacher.request("resume_round", key);
    await restored.state("active", waitingResume.revision);
    await first.request("round_failed", { ...key, attempt_id: nextCard?.attempt_id });
    const review = await teacher.state("review", waitingResume.revision);
    expect(review.payload.private?.review_attempts).toHaveLength(2);
    const guesserReview = await restored.state("review", waitingResume.revision);
    expect(guesserReview.payload.private).toBeUndefined();
    expect((await restored.request("get_review", { ...key, offset: 0 }, "error")).code).toBe("UNAUTHORIZED");
    const reviewPage = await teacher.request("get_review", { ...key, offset: 0 }, "review");
    expect(reviewPage.payload?.items).toHaveLength(2);

    await teacher.request("edit_attempt", { ...key, attempt_id: nextCard?.attempt_id, guessed: true });
    expect((await teacher.request("confirm_round", { ...key, expected_review_version: 0 }, "error")).code)
      .toBe("STALE_REVIEW");
    await teacher.request("confirm_round", { ...key, expected_review_version: 1 });
    const secondRound = await restored.state("awaiting_ready", review.revision);
    expect(secondRound.payload.game.scores).toEqual({ "p-1": 2, "p-2": 2 });

    const secondKey = roundKey(secondRound);
    await restored.request("ready", secondKey);
    const secondActive = await restored.state("active", secondRound.revision);
    await restored.request("round_failed", { ...secondKey, attempt_id: secondActive.payload.private?.current_card?.attempt_id });
    await restored.state("review", secondActive.revision);
    await restored.request("confirm_round", { ...secondKey, expected_review_version: 0 });
    const finished = await late.state("finished");
    expect(finished.payload.game.report_available).toBe(true);
    expect(finished.payload.game.scores).toEqual({ "p-1": 2, "p-2": 2 });
    const report = await late.request("get_report", { game_id: key.game_id, offset: 0 }, "report");
    expect(report.payload?.items).toHaveLength(3);

    const html = await (await request.get("/")).text();
    for (const privateValue of candidates) {
      expect(html).not.toContain(privateValue);
      expect(JSON.stringify(await second.rawEvents())).not.toContain(privateValue);
    }
    const credentialLeaked = html.includes(String(credentials.recovery_token)) ||
      (await second.rawEvents()).filter((event) => event.type !== "session_welcome")
        .some((event) => JSON.stringify(event).includes(String(credentials.recovery_token)));
    expect(credentialLeaked).toBe(false);
    await teacher.request("return_to_lobby", { game_id: key.game_id });
    const lobby = await late.state("lobby", finished.revision);
    expect(lobby.payload.session.members.some((member) => member.id === joinedLate.participant_id)).toBe(true);
    await teacher.request("start_game", { allow_smaller_hat: true });
    const nextGame = await late.state("awaiting_ready", lobby.revision);
    expect(nextGame.payload.game.id).not.toBe(key.game_id);
    expect(nextGame.payload.game.scores).toEqual({ "p-1": 0, "p-2": 0, "p-3": 0 });
  } finally {
    await Promise.all(peers.map((peer) => peer.context.close()));
  }
});

test("проверка Origin и права на настройку лобби", async ({ browser, baseURL, request }) => {
  const forbidden = await request.get("/ws", { headers: {
    Connection: "Upgrade", Upgrade: "websocket", Origin: "https://unrelated.example",
    "Sec-WebSocket-Version": "13", "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
  } });
  expect(forbidden.status()).toBe(403);
  const [host, player, removed] = await Promise.all([
    Peer.open(browser, baseURL!, "host"),
    Peer.open(browser, baseURL!, "player"),
    Peer.open(browser, baseURL!, "removed"),
  ]);
  try {
    expect((await player.request("sync", {}, "error")).code).toBe("UNAUTHORIZED");
    const room = await welcome(host, "create_session", { name: "Host" });
    const joinedPlayer = await welcome(player, "join_session", { name: "Player", code: room.code });
    const joinedRemoved = await welcome(removed, "join_session", { name: "Removed", code: room.code });
    expect((await player.request("set_teacher_participation", { participate: true }, "error")).code)
      .toBe("UNAUTHORIZED");
    await host.request("set_teacher_participation", { participate: true });
    await host.request("reorder_players", {
      ordered_ids: [joinedRemoved.participant_id, joinedPlayer.participant_id, room.participant_id],
    });
    await host.request("remove_member", { target_id: joinedRemoved.participant_id });
    await removed.waitForClosed();
    await host.request("transfer_teacher", { target_id: joinedPlayer.participant_id });
    const revision = (await host.state("lobby")).revision;
    await expect.poll(async () => (await player.rawEvents()).some((item) => {
      if (item.type !== "snapshot" || (item.revision ?? 0) <= revision) return false;
      const state = item as Snapshot;
      return state.payload.session.teacher_id === joinedPlayer.participant_id &&
        state.payload.self.is_teacher && state.payload.session.members.length === 2;
    })).toBe(true);
  } finally {
    await Promise.all([host, player, removed].map((peer) => peer.context.close()));
  }
});
