const send = document.querySelector("#echo-send");

if (send) {
  const connectionStatus = document.querySelector("#connection-status");
  const storageStatus = document.querySelector("#storage-status");
  const field = document.querySelector("#echo-message");
  const sendError = document.querySelector("#send-error");
  const result = document.querySelector("#echo-result");
  const storageKey = "english-hat-poc-last-message";
  const url = new URL("/ws/echo", window.location.href);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";

  let socket;
  let retry;
  let retryDelay = 1000;

  try {
    const stored = sessionStorage.getItem(storageKey);
    sessionStorage.setItem(storageKey, stored ?? "");
    if (stored) result.textContent = stored;
    storageStatus.textContent = "Доступно";
  } catch {
    storageStatus.textContent = "Недоступно";
  }

  function reconnect() {
    send.disabled = true;
    connectionStatus.textContent = "Связь прервана. Переподключение…";
    retry = setTimeout(connect, retryDelay);
    retryDelay = Math.min(retryDelay * 2, 10000);
  }

  function connect() {
    connectionStatus.textContent = "Подключение…";
    try {
      socket = new WebSocket(url);
    } catch {
      reconnect();
      return;
    }

    const active = socket;
    active.addEventListener("open", () => {
      retryDelay = 1000;
      send.disabled = false;
      connectionStatus.textContent = "Подключено";
    });
    active.addEventListener("message", ({ data }) => {
      result.textContent = data;
      try {
        sessionStorage.setItem(storageKey, data);
      } catch {
        storageStatus.textContent = "Недоступно";
      }
    });
    active.addEventListener("close", () => {
      if (socket === active) reconnect();
    });
  }

  function sendMessage() {
    sendError.textContent = "";
    if (!field.reportValidity()) return;
    if (socket?.readyState !== WebSocket.OPEN) {
      sendError.textContent = "Дождитесь подключения, затем повторите отправку.";
      return;
    }
    if (socket.bufferedAmount > 4096) {
      sendError.textContent = "Дождитесь отправки предыдущих сообщений.";
      return;
    }
    socket.send(field.value);
    field.value = "";
  }

  send.addEventListener("click", sendMessage);
  field.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.isComposing) sendMessage();
  });

  window.addEventListener("pagehide", () => {
    clearTimeout(retry);
    const active = socket;
    socket = undefined;
    active?.close();
  });
  window.addEventListener("pageshow", (event) => {
    if (event.persisted) connect();
  });

  connect();
}
