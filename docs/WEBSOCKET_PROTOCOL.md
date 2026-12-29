# WebSocket-протокол v1

Игровой маршрут `/ws` реализует локальный режим Classic с карточками преподавателя. Встроенный словарь, CEFR, тематики, справочные поля и дополнительные режимы появятся на этапе словарей.

## 1. Транспорт

Один WebSocket на текущую вкладку, например `/ws` по WSS в production. JSON UTF-8, snake_case, версия протокола 1. Серверная роль привязана к соединению после create/join/resume. TLS обязателен в production. Не использовать URL для секретов.

При локальном запуске на loopback без явного `ENGLISH_HAT_ORIGIN` сервер принимает origin по адресу привязки и `http://localhost` с тем же портом. При заданном `ENGLISH_HAT_ORIGIN` принимается указанное значение.

Общий формат команды:

```json
{
  "v": 1,
  "type": "word_guessed",
  "request_id": "a unique client-generated id",
  "payload": {
    "game_id": "game-1",
    "round_id": "round-12",
    "attempt_id": "attempt-45"
  }
}
```

Идентификаторы в примерах условные, в реализации — opaque ID. Для команды изменения состояния request_id обязателен и уникален в пределах участника. При ретрае отправляется тот же ID и payload. Сервер держит ограниченный кеш обработанных запросов на участника, а доменные guards обеспечивают защиту и после его вытеснения. Переиспользование request_id с другим payload отклоняется. Для новых соединений до идентификации не допускать повторного создания комнаты при неопределённом результате запроса: вернуть понятный экран повторного входа/восстановления, а при необходимости ввести короткий кеш pre-auth запросов по случайному ключу.

## 2. Подключение

Первое содержательное сообщение: create_session, join_session или resume_session. Сервер отвечает session_welcome с participant_id, кодом, session_id и recovery_token (выдача/ротация при вступлении, не в общем snapshot). Сразу затем — персонализированный snapshot. Секрет сохраняется локально, не показывается остальным. При повторном входе resume_session передаёт session_id, participant_id и recovery_token, сервер проверяет секрет и возвращает актуальное состояние.

```json
{"v":1,"type":"create_session","request_id":"1","payload":{"name":"Teacher"}}
```

```json
{"v":1,"type":"join_session","request_id":"2","payload":{"code":"K7M4QX","name":"Ivan"}}
```

```json
{"v":1,"type":"resume_session","request_id":"3","payload":{"session_id":"s-1","participant_id":"p-1","recovery_token":"opaque-secret"}}
```

```json
{"v":1,"type":"session_welcome","request_id":"2","payload":{"session_id":"s-1","participant_id":"p-1","code":"K7M4QX","recovery_token":"opaque-secret"}}
```

Токены в примерах не настоящие. Сервер передаёт `recovery_token` только при создании и входе. Повторный `resume_session` с действующим токеном заменяет старое соединение и возвращает `session_welcome` без токена. Старое соединение получает код закрытия `4001` (`connection_replaced`) и ждёт явного действия пользователя. При неопределённом результате `create_session` или `join_session` клиент не повторяет запрос автоматически в новом соединении.

## 3. Команды

Все поля ниже — внутри payload. Для команд активной партии game_id обязателен; для действий над раундом также round_id. Нельзя определять пользователя по присланному user_id.

| Команда | Роль | Фаза | payload сверх общих полей |
|---|---|---|---|
| create_session / join_session / resume_session | до входа | — | см. выше |
| sync | любой | любая | last_revision (optional) |
| leave_session | любой | любая | — |
| set_teacher_participation | ведущий | lobby | participate: bool |
| reorder_players | ведущий | lobby | ordered_ids: список всех активных IDs без дублей |
| shuffle_players | ведущий | lobby | — |
| remove_member | ведущий | lobby | target_id |
| transfer_teacher | ведущий | любая после входа | target_id |
| claim_teacher | подключённый член | ведущий отсутствует после grace period | — |
| update_settings | ведущий | lobby/между кругами; во время игры — pending | settings (полный валидированный объект) |
| upsert_custom_cards | ведущий | lobby / граница круга / пустая шляпа | cards, replace (bool); в пределах лимита |
| start_game | ведущий | lobby | allow_smaller_hat: bool |
| ready | объясняющий | awaiting_ready | — |
| word_guessed | объясняющий | active | attempt_id |
| round_failed | объясняющий | active | attempt_id |
| pause_round | ведущий | countdown/active | — |
| resume_round | ведущий | paused | — (активная пара должна быть online) |
| cancel_round | ведущий | paused/awaiting_ready | — |
| skip_unavailable_round | ведущий | awaiting_ready | reason (например disconnected) |
| edit_attempt | объясняющий/ведущий-наблюдатель | review | attempt_id, guessed: bool |
| confirm_round | объясняющий/ведущий | review | expected_review_version |
| start_next_circle | ведущий | between_circles | allow_smaller_hat: bool |
| refill_hat | ведущий | hat_exhausted | allow_smaller_hat |
| finish_game | ведущий | любая игровая фаза | — |
| return_to_lobby | ведущий | finished | — |
| ping | любой | любая | client_time_ms |
| get_review | объясняющий/ведущий-наблюдатель | review | offset, начиная с 0 |
| get_report | член комнаты | finished | offset, начиная с 0 |

Текущий `upsert_custom_cards` принимает `cards: [{"word":"ice cream"}]` и `replace`. При `replace: true` батч заменяет набор, при `false` добавляет или обновляет карточки по нормализованному написанию. Максимум 1 000 карточек в комнате, слово или выражение до 80 символов. Расширенный словарный формат описан в DICTIONARY. Для большого списка отправляйте несколько небольших батчей.

В `update_settings.payload.settings` принимаются `duration_sec` (15–120), `hat_size` (10–300), `return_unmatched`, `refill_on_empty` и, только в лобби, необязательное `circles` (`all_pairs` или число). Во время партии к `update_settings` и `upsert_custom_cards` добавляется `game_id`. Чтобы расширить набор, сначала отправьте `upsert_custom_cards`, затем `refill_hat` с параметром `allow_smaller_hat`. В `skip_unavailable_round` поддерживается причина `disconnected`. Протокол не предоставляет команду «пропустить слово».

После edit_attempt сервер увеличивает review_version; confirm_round проверяет эту версию, чтобы устаревший экран не утвердил незамеченное изменение. Для стартов/применения настроек можно добавить expected_settings_version при необходимости; команды валидируются относительно актуальной фазы. Применение finish_game в активном раунде переводит его в review с причиной teacher_stop и флагом finish_after_review; в отсутствие выданных слов завершает сразу. В countdown слово ещё не выдавалось. Отмена/пропуск ходов — исключительные действия при техническом сбое (см. правила).

## 4. События

| Событие | Содержание |
|---|---|
| session_welcome | приватные данные соединения |
| snapshot | персонализированный снимок с revision и server_time_ms |
| ack | request_id, applied_revision; только отправителю |
| error | request_id (если есть), code, message, current_revision (где известно); только отправителю |
| pong | client_time_ms, server_time_ms |
| session_closed | причина закрытия, например expired/removed |
| review | запрошенная страница карточек проверяемого раунда |
| report | запрошенная страница отчёта завершённой партии |

На успешно принятую команду отправляем ack автору и свежие персонифицированные snapshots затронутым подключённым игрокам. Не полагаться на порядок прихода ack vs snapshot; UI применяет только свежие снимки revision >= предыдущего, snapshot одного revision может уточнять привязанный к текущему моменту таймер при sync. Семантика revision — счётчик доменных изменений комнаты, а не кадров таймера. События времени/дисконнекта без пользовательской команды тоже меняют revision.

### Публичная часть snapshot

```json
{
  "v": 1,
  "type": "snapshot",
  "revision": 14,
  "server_time_ms": 1800000000000,
  "payload": {
    "session": {
      "id": "s-1",
      "code": "K7M4QX",
      "teacher_id": "p-0",
      "members": [
        {"id":"p-0","name":"Teacher","connected":true},
        {"id":"p-1","name":"Ivan","connected":true},
        {"id":"p-2","name":"Anna","connected":true}
      ]
    },
    "self": {"id":"p-2","is_teacher":false,"role":"guesser"},
    "phase": "active",
    "game": {
      "id": "g-1",
      "ordered_player_ids": ["p-1","p-2"],
      "circle": 1,
      "circle_count": 1,
      "round": 1,
      "scores": {"p-1":0,"p-2":0},
      "round_info": {
        "id":"r-1",
        "explainer_id":"p-1",
        "guesser_id":"p-2",
        "guessed_count":1,
        "shown_count":2,
        "remaining_ms":18420,
        "deadline_server_ms":1800000018420,
        "end_reason":null
      },
      "hat_remaining": 98
    },
    "settings": {
      "duration_sec":30,
      "hat_size":100,
      "mode":"classic",
      "source":"custom",
      "return_unmatched":true,
      "refill_on_empty":true,
      "circles":"all_pairs"
    },
    "pending_settings":null
  }
}
```

`self.role` принимает `explainer`, `guesser`, `observer` или `lobby`. `is_teacher` и принадлежность к `ordered_player_ids` определяют дополнительные возможности. `game` равен `null` в лобби, `round_info` равен `null` между кругами и на финале. Индексы круга и раунда начинаются с единицы. В `review` публично передаётся `round_info.review_version`. В `paused` передаются `pause_reason`, `paused_phase` и `remaining_ms`. В `countdown` дедлайн относится к отсчёту до показа слова.

### Приватное дополнение только для объясняющего

Внутри payload:

```json
{
  "private": {
    "current_card": {
      "attempt_id":"a-2",
      "word":"Reluctant",
      "taboo_words":[]
    }
  }
}
```

taboo_words передаётся только в соответствующем режиме, иначе пуст. В countdown, awaiting_ready, между кругами нет current_card. На паузе активного раунда карточка остаётся доступна разрешённым ролям.

### Планируемые словарные поля преподавателя-наблюдателя

```json
{
  "private": {
    "current_card": {
      "attempt_id":"a-2",
      "word":"Reluctant",
      "level":"B2",
      "part_of_speech":"adjective",
      "translation_ru":"испытывающий нежелание",
      "ipa":"/rɪˈlʌk.tənt/",
      "definition_en":"Unwilling or hesitant to do something.",
      "examples_en":["She was reluctant to share her opinion."],
      "taboo_words":[]
    }
  }
}
```

В `review` разрешённые роли получают первые 50 записей в `private.review_attempts` вида `{attempt_id, word, guessed}`. Если `private.review_next_offset` содержит число, следующую страницу можно запросить через `get_review`. Ответ `review` включает `review_version`, `items` и `next_offset`. Преподаватель-игрок в роли объясняющего получает обычную проекцию объясняющего. Для остальных ролей поля приватных карточек отсутствуют целиком.

В `finished` снимок содержит рейтинг, причину окончания и `game.report_available`. `get_report` возвращает до 50 строк за запрос и `next_offset` для продолжения. Каждая строка содержит данные раунда и одну попытку либо `attempt: null` для хода без выдач. Отчёт доступен до команды `return_to_lobby`.

## 5. Ошибки

```json
{"v":1,"type":"error","request_id":"req-5","code":"STALE_ATTEMPT","message":"Это слово уже обработано","current_revision":19}
```

Минимальные коды: INVALID_MESSAGE, UNSUPPORTED_VERSION, UNAUTHORIZED, INVALID_PHASE, SESSION_NOT_FOUND, SESSION_FULL, INVALID_CODE, INVALID_NAME, INVALID_SETTINGS, NO_ELIGIBLE_WORDS, NOT_ENOUGH_PLAYERS, STALE_GAME, STALE_ROUND, STALE_ATTEMPT, STALE_REVIEW, TIMER_EXPIRED, RATE_LIMITED, RECOVERY_FAILED, INTERNAL_ERROR. Ошибка не должна раскрывать секрет или отображать stack trace. По stale/error клиент запрашивает sync либо получает свежий snapshot.

## 6. Пример последовательности

1. Преподаватель создаёт сессию, ученики подключаются.
2. update_settings → start_game → snapshot awaiting_ready.
3. ready → countdown → server timer event → active, первая карточка только разрешённым ролям.
4. word_guessed(attempt_id=A) → увеличивается предварительный счёт, выдаётся B.
5. Серверный deadline → review; B остаётся последней показанной карточкой.
6. edit_attempt(B,true) → review_version увеличивается; confirm_round(expected_review_version) → очки обоим и возврат слова по итоговому статусу.
7. В следующем раунде новая пара. После последнего раунда круга between_circles; ведущий применяет настройки и start_next_circle.
8. После последнего подтверждённого раунда finished, отчёт доступен всем.

## 7. Проверки протокола

Тестировать на двух и более независимых соединениях: подмена роли; запрос отгадывающего на слово; утечка через snapshot/ошибку/HTML; повторная команда; конкурентное нажатие на границе таймера; устаревший review_version; reconnect со старой вкладкой; отсутствие падения комнаты при медленном клиенте; отказ поддельного токена; несовместимая версия; пауза и смена режима. Клиент должен принимать новые неизвестные необязательные поля без падения.
