# The Hat

[Русская версия](#русская-версия)

The Hat is a multiplayer browser game for practicing spoken English in online classes. Players take turns describing and guessing English words in pairs. The teacher can play or host as an observer, help the class, and manage rounds.

The game runs in a standalone browser tab. Embedding it in a Holst board is planned. Each participant uses a separate client, and the server keeps the session in sync. Players use their class’s existing voice call.

## Current status

All five game modes are playable locally with the built-in pilot dictionary. The pilot contains 336 cards across A1–C2, including words, phrases, phrasal verbs, and idioms. The custom card editor is temporarily hidden. Classroom review and testing on a live Holst board are pending.

## MVP goals

- Rooms with short join codes, a lobby, and repeat games without accounts.
- A teacher who can host while playing or observing.
- Round-robin pairing for groups of two or more active players.
- A shared hat of words for each game, with custom lists and filters for topics and CEFR levels.
- A synchronized timer, pauses, early stops for rule violations, and editable round results.
- Five game modes covering Classic, Taboo, One Word, Idioms, and Phrasal Verbs.
- Settings that can change between circles, plus a word history and a learning report at the end.
- Reconnection and recovery of the current session.

## Stack and deployment

Rust, Axum, Tokio, Leptos, WebSocket, Serde, and JSON dictionaries. A single server instance holds rooms in memory. PostgreSQL is a possible future addition if persistent history or accounts are needed.

GitHub Actions builds the production image for a dedicated Docker container behind Nginx. First deployment requires approval. [Deployment guide](docs/DEPLOYMENT.md)

## Documentation

The detailed project documentation is currently in Russian.

| Document | Contents |
|---|---|
| [Game rules](docs/GAME_RULES.md) | Pairing, scoring, the shared hat, and game modes |
| [Requirements](docs/REQUIREMENTS.md) | Features, user interfaces, and acceptance criteria |
| [Architecture](docs/ARCHITECTURE.md) | Domain model, game states, security, and deployment |
| [WebSocket protocol](docs/WEBSOCKET_PROTOCOL.md) | Commands, events, payloads, and synchronization |
| [Dictionary](docs/DICTIONARY.md) | Word card format, filters, and validation |
| [Roadmap](docs/ROADMAP.md) | Implementation stages, testing, and open questions |

The rules and requirements describe the agreed game behavior. Architecture and protocol details can evolve within those rules. The roadmap lists assumptions to validate in class. Agree on changes to game mechanics before updating the related documents. Registration, a database, voice calling, payments, and AI judging are outside the MVP.

## Run locally

Use the Rust toolchain pinned in `rust-toolchain.toml` and cargo-leptos 0.3.7.

```sh
cargo install cargo-leptos --version 0.3.7 --locked
cargo leptos build --lib-cargo-args=--locked --bin-cargo-args=--locked
./target/debug/english_hat
```

1. Open `http://localhost:3000/` or `http://127.0.0.1:3000/`. English is the default. Select **RU** to switch to Russian or **EN** to switch back. The browser saves your preference.
2. Create a room and share its code. Players join from separate tabs or browsers.
3. Choose a mode and filters in **Game settings**. New rooms use the **Built-in dictionary**. Save any changes and select **Start game**. For a short list, confirm that you want to play with fewer cards.

Reloading a tab restores your place through `sessionStorage` when available. The open tab shows your private recovery details if the connection stays down for five seconds after the client detects the loss. The panel closes when automatic reconnection succeeds. You can also save the details under **Room menu** → **Recovery details**. To restore your place manually, select **I have recovery details** on the start screen.

The diagnostic page at `http://127.0.0.1:3000/probe` uses a separate shared channel. Use sample text because every connected client on that channel receives each message.

## Run checks

For browser tests, install Node.js and Chromium. Playwright starts the built server when port 3000 is available. Set `ENGLISH_HAT_E2E_PORT` to use a separate port.

```sh
cargo test --locked --features ssr
cd tests/e2e
npm ci
npx playwright install chromium
npx playwright test --project=chromium
```

## Verify an HTTPS test deployment

Set `ENGLISH_HAT_ORIGIN` to the public app origin, for example `https://hat-test.example`, with no path or trailing slash. The reverse proxy must forward WebSocket upgrades to `/ws`. For the diagnostic page, set `ENGLISH_HAT_POC_ORIGIN` the same way and forward upgrades to `/ws/echo`. For iframe testing, set `Content-Security-Policy: frame-ancestors` to allow the verified Holst parent origins.

Open `/probe` inside Holst and in a separate tab or on a second board. Send a sample message in each direction. Check WSS in the browser developer tools, reload the board, and test a brief network interruption to verify recovery and reconnection.

## License

The project’s code and original assets are released under the [Unlicense](LICENSE). The Hat is based on the [Leptos/Axum starter template](https://github.com/leptos-rs/start-axum). Third-party dependencies retain their own licenses. Cards based on Octanove and Wiktionary are shared under CC BY-SA 4.0. [Dictionary credits and terms](docs/DICTIONARY.md#атрибуция-пилотного-набора)

## Artwork

The header uses [hat-icon.png](public/hat-icon.png). The browser tab uses the same artwork in [favicon.ico](public/favicon.ico).

<details>
<summary>Landing page artwork</summary>

The [hat illustration](public/hat-portrait.webp) was generated with ImageGen and saved as WebP.

> Use case: product-mockup. Asset type: vertical editorial photograph for the landing panel of The Hat, a classroom word-guessing game. Primary request: a deep aubergine felt top hat, soft and slightly tilted, with three blank ivory paper slips and a single terracotta slip floating just above the opening, a few small paper flecks. Real handmade felt and paper textures, contemporary board-game product photography, clean matte muted lavender studio sweep with soft directional light and a grounded shadow. Center the hat and slips with breathing room, close portrait crop, subject fills about 70% of frame. A playful but sophisticated warm mood. Blank papers, no lettering or numbers, no logos, no watermark.

</details>

---

## Русская версия

The Hat — многопользовательская веб-игра для разговорной практики английского языка в онлайн-школе. Участники по очереди объясняют друг другу английские слова, не называя их напрямую. Преподаватель может играть наравне с учениками либо наблюдать, помогать и управлять ходом занятия.

Игра должна работать как самостоятельная веб-страница и как интерактивное приложение внутри iframe на доске Holst. У каждого пользователя собственный экземпляр интерфейса; согласованное состояние поддерживает наш сервер. Голосовая связь уже существует на уроке и в проект не входит.

## Текущий статус

Локально доступны все пять режимов со встроенным пилотным словарём. В наборе 336 карточек уровней A1–C2, включая слова, фразы, фразовые глаголы и идиомы. Редактор карточек ведущего временно скрыт. Педагогическая вычитка и проверка на живой доске Holst ещё впереди.

## Цели MVP

- Сессии без регистрации, подключение по короткому коду, лобби и повторные партии.
- Преподаватель-ведущий, играющий либо наблюдающий.
- Круговая ротация пар для любого количества активных игроков от двух.
- Общая шляпа слов на партию; темы, несколько уровней CEFR, собственные наборы.
- Синхронный таймер, паузы, остановка при нарушении, редактирование результатов раунда.
- Пять режимов/предустановок: Classic, Taboo, One Word, Idioms, Phrasal Verbs.
- Коррекция настроек между кругами; история и образовательный отчёт после партии.
- Переподключение и восстановление текущего состояния.

## Стек и размещение

Rust, Axum, Tokio, Leptos, WebSocket, Serde, JSON-словари. Одна серверная инстанция и состояние сессий в памяти. В перспективе — PostgreSQL, если появится потребность в постоянной истории и аккаунтах.

GitHub Actions собирает образ для отдельного контейнера за Nginx на `hat.tiersall.com`. Первый запуск требует согласования. [Инструкция по развёртыванию](docs/DEPLOYMENT.md)

## Документация

| Документ | Назначение |
|---|---|
| [GAME_RULES](docs/GAME_RULES.md) | Нормативные правила, ротация, очки, шляпа, режимы |
| [REQUIREMENTS](docs/REQUIREMENTS.md) | Функциональные требования, интерфейсы и критерии приёмки |
| [ARCHITECTURE](docs/ARCHITECTURE.md) | Доменные объекты, состояния, безопасность, развёртывание |
| [WEBSOCKET_PROTOCOL](docs/WEBSOCKET_PROTOCOL.md) | Команды, события, форматы и синхронизация |
| [DICTIONARY](docs/DICTIONARY.md) | Модель словаря, фильтры и валидация |
| [ROADMAP](docs/ROADMAP.md) | Этапы реализации, тестирование, открытые вопросы |

## Как использовать документацию

Правила и требования описывают согласованное поведение продукта. Архитектура и протокол — проектные предложения, которые можно уточнять при реализации без изменения правил. Допущения, требующие проверки на уроке, выделены отдельно.

В случае противоречий не менять механику молча: сначала согласовать изменение правил и синхронно обновить связанные документы. Не добавлять регистрацию, базу данных, голосовую связь, платежи или ИИ-проверку в MVP без отдельного решения.

## Локальный запуск

Для локальной сборки используется Rust из `rust-toolchain.toml` и `cargo-leptos` 0.3.7.

```sh
cargo install cargo-leptos --version 0.3.7 --locked
cargo leptos build --lib-cargo-args=--locked --bin-cargo-args=--locked
./target/debug/english_hat
```

Откройте `http://127.0.0.1:3000/` или `http://localhost:3000/`. Интерфейс по умолчанию на английском. Кнопка **RU** в шапке включает русский, кнопка **EN** возвращает английский. Выбор сохраняется в браузере. Ведущий создаёт комнату и делится кодом. Игроки вводят код в независимых вкладках или браузерных контекстах. Для новой комнаты выбран **Built-in dictionary** («Встроенный словарь»). Ведущий может изменить режим и фильтры, сохранить настройки и нажать **Start game** («Начать игру»). Для короткого набора подтвердите старт с меньшим числом карточек.

При перезагрузке вкладка восстанавливает своё место через `sessionStorage`, если хранилище доступно. Если связь не восстановилась в течение пяти секунд после обнаружения обрыва, открытая вкладка показывает секретные данные восстановления. Панель закрывается после успешного переподключения. Данные также можно сохранить через **Room menu** → **Recovery details** («Меню комнаты» → «Данные восстановления»). Для ручного входа нажмите **I have recovery details** («Есть данные восстановления») и вставьте сохранённый текст.

Страница `http://127.0.0.1:3000/probe` проверяет транспорт через отдельный тестовый канал. Сообщения этого канала получают все подключённые к нему клиенты, поэтому используйте вымышленный текст.

Браузерная проверка требует Node.js и Chromium. Если порт 3000 свободен, Playwright запустит собранный сервер сам. Для запуска на отдельном порту задайте `ENGLISH_HAT_E2E_PORT`.

```sh
cd tests/e2e
npm ci
npx playwright install chromium
npx playwright test --project=chromium
```

## Проверка на тестовом HTTPS-адресе

На стороне сервера задайте `ENGLISH_HAT_POC_ORIGIN` равным публичному origin приложения, например `https://hat-test.example`, без пути и завершающего `/`. Прокси должен передавать WebSocket Upgrade на `/ws/echo`. Встраивание разрешается через `Content-Security-Policy: frame-ancestors` для подтверждённой цепочки родительских origins Holst.

Откройте `/probe` на доске Holst и в независимой вкладке либо во второй доске. Отправьте по сообщению в обе стороны. Проверьте WSS в средствах разработчика, затем перезагрузите доску, проверьте восстановление последнего сообщения и повторите обмен. Кратковременно отключите сеть и после её восстановления проверьте, что соединение снова доступно.

## Игровые комнаты

Интерфейс Leptos подключается к игровому маршруту `/ws` по [протоколу](docs/WEBSOCKET_PROTOCOL.md). На стенде с HTTPS задайте `ENGLISH_HAT_ORIGIN` равным публичному origin приложения и проксируйте Upgrade на `/ws`.

<details>
<summary>Иллюстрация стартового экрана</summary>

Файл [public/hat-portrait.webp](public/hat-portrait.webp) подготовлен встроенным ImageGen и сохранён в WebP для загрузки в браузере. [Исходный запрос](#artwork) приведён в английской версии.

</details>

## Лицензия

Код и оригинальные материалы проекта распространяются по [Unlicense](LICENSE). Проект создан на основе [шаблона Leptos/Axum](https://github.com/leptos-rs/start-axum). У сторонних зависимостей свои лицензии. Карточки на основе Octanove и Wiktionary распространяются на условиях CC BY-SA 4.0. [Атрибуция и условия использования словарей](docs/DICTIONARY.md#атрибуция-пилотного-набора)
