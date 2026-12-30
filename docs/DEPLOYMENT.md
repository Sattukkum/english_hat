# Развёртывание The Hat

GitHub Actions проверяет проект, собирает production-образ на Linux x86-64, запускает контейнер и проверяет его HTTP-ответы. После этого образ публикуется как `ghcr.io/sattukkum/english_hat:sha-<полный SHA>`. На VPS работает один контейнер с портом `127.0.0.1:3001`. Nginx принимает HTTPS и WSS для `hat.tiersall.com`.

Финальный образ на Distroless Debian 13 содержит приложение со встроенным словарём, статические ресурсы, условия лицензий и BusyBox для healthcheck. Контейнер запускается с непривилегированным UID. [Distroless](https://github.com/GoogleContainerTools/distroless)

## Первоначальная настройка VPS

На VPS проверьте архитектуру (`uname -m` должен вернуть `x86_64`), установленный Docker Engine (28 или новее для публикации порта на loopback), Docker Compose v2 с поддержкой `up --wait`, команды `flock` и `curl`, свободное место, память и порт. Выполните проверку отдельно от запуска приложения.

```sh
uname -m
docker version
docker compose version
free -h
df -h /
sudo ss -ltn '( sport = :3001 )'
sudo docker stats --no-stream
```

Compose задаёт лимит 384 МиБ, 1 vCPU, 96 процессов и ротацию логов 2 × 5 МиБ. Политика `unless-stopped` перезапускает контейнер при завершении процесса. Docker помечает контейнер с неработающей проверкой как `unhealthy`. Проверка доступности `GET /healthz` возвращает `204` после запуска приложения и загрузки встроенного словаря. Комнаты хранятся в памяти и теряются при замене контейнера. Развёртывайте между занятиями. [Публикация портов Docker](https://docs.docker.com/engine/network/port-publishing/) · [Docker Compose up](https://docs.docker.com/reference/cli/docker/compose/up/)

Из доверенной копии репозитория установите файлы за пределами домашнего каталога SSH-пользователя. Обновляйте эти файлы тем же способом после изменений Compose или скрипта развёртывания.

```sh
sudo install -d -m 0755 -o root -g root /opt/the-hat
sudo install -m 0644 -o root -g root compose.yaml /opt/the-hat/compose.yaml
sudo install -m 0755 -o root -g root deploy/deploy.sh /opt/the-hat/deploy.sh
```

Создайте отдельного пользователя `the-hat-deploy` с оболочкой `/bin/bash` и доступом по отдельному SSH-ключу. Его sudo-правило разрешает только запуск указанного скрипта без аргументов. Добавьте правило через `sudo visudo -f /etc/sudoers.d/the-hat-deploy` и проверьте `sudo visudo -c`.

```sh
sudo useradd --create-home --user-group --shell /bin/bash the-hat-deploy
sudo install -d -m 0700 -o the-hat-deploy -g the-hat-deploy /home/the-hat-deploy/.ssh
```

```sudoers
the-hat-deploy ALL=(root) NOPASSWD: /opt/the-hat/deploy.sh ""
```

В `/home/the-hat-deploy/.ssh/authorized_keys` добавьте публичную часть выделенного ключа с ограничением ниже. Назначьте владельцем файла `the-hat-deploy:the-hat-deploy`, права `0600`. Запишите подтверждённый ключ хоста VPS для GitHub Actions. Сверьте его отпечаток по уже доверенному каналу.

```text
restrict,command="sudo -n /opt/the-hat/deploy.sh" ssh-ed25519 <публичный ключ CI>
```

После первой публикации проверьте права пакета GHCR. Публичный пакет можно загружать анонимно. Для закрытого пакета выполните вход в GHCR от root на сервере через `docker login --password-stdin` с токеном чтения `read:packages`. Docker использует это подключение при загрузке образа. [GHCR и права пакетов](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry)

## Настройка GitHub Actions

Создайте Environment `production` и ограничьте его веткой `main`. Если нужен просмотр каждого деплоя перед запуском, включите Required reviewers. [Настройка окружений GitHub](https://docs.github.com/en/actions/reference/workflows-and-actions/deployments-and-environments)

| Secret окружения `production` | Значение |
|---|---|
| `DEPLOY_HOST` | SSH-имя или адрес VPS |
| `DEPLOY_USER` | `the-hat-deploy` |
| `DEPLOY_SSH_KEY` | Закрытый ключ выделенного пользователя |
| `DEPLOY_KNOWN_HOSTS` | Запись SSH host key для значения `DEPLOY_HOST`, сверенная с VPS |

Встроенный `GITHUB_TOKEN` используется CI для GHCR и чтения текущего SHA ветки. Дополнительный секрет для публикации образа не нужен. SSH рассчитан на порт 22.

Переменная репозитория `PRODUCTION_DEPLOY_ENABLED` разрешает отправку на VPS только при значении `true`. До согласования первого запуска оставьте её незаданной. После включения push в `main` запускает проверки, публикацию и деплой. Для ручного запуска выберите **Actions → CI → Run workflow**, ветку `main`. Запуск также проходит проверки. Перед SSH CI сверяет SHA с текущей вершиной `main`, чтобы старый результат сборки не заменил более новое обновление.

| Переменная | Назначение |
|---|---|
| `IMAGE_TAG` | Тег `sha-<полный SHA>`. Скрипт передаёт его в Compose |
| `ENGLISH_HAT_ORIGIN` | Установлен в Compose как `https://hat.tiersall.com`. Разрешённый Origin игрового WebSocket |
| `ENGLISH_HAT_TRUST_PROXY` | В Compose включён для чтения адреса, который Nginx устанавливает в `X-The-Hat-Client-IP`. Backend доступен Nginx по loopback. Для прямого доступа этот режим оставляют выключенным |
| `LEPTOS_SITE_ADDR`, `LEPTOS_SITE_ROOT`, `LEPTOS_OUTPUT_NAME`, `LEPTOS_SITE_PKG_DIR` | Заданы в Dockerfile для внутреннего порта и ресурсов контейнера |

## Nginx, HTTPS и Holst

Настройте DNS для `hat.tiersall.com`, затем используйте отдельный виртуальный хост из [deploy/nginx/the-hat.conf](../deploy/nginx/the-hat.conf). Существующие виртуальные хосты Tiersall и Saxbot сохраняют свои настройки. Если сертификата для этого имени ещё нет, сначала установите HTTP-блок из файла и выпустите сертификат существующим Certbot. Пример для HTTP-01 с webroot, выполняется из корня доверенной копии репозитория.

```sh
sudo install -d -m 0755 /var/www/letsencrypt
sed -n '1,/^}/p' deploy/nginx/the-hat.conf | sudo tee /etc/nginx/sites-available/the-hat.conf >/dev/null
sudo ln -s /etc/nginx/sites-available/the-hat.conf /etc/nginx/sites-enabled/the-hat.conf
sudo nginx -t && sudo systemctl reload nginx
sudo certbot certonly --webroot -w /var/www/letsencrypt -d hat.tiersall.com
sudo install -m 0644 deploy/nginx/the-hat.conf /etc/nginx/sites-available/the-hat.conf
sudo nginx -t && sudo systemctl reload nginx
```

Проверьте действующее автоматическое продление сертификатов и reload Nginx после успешного продления. Если IPv6 на хосте отключён, уберите строки `listen [::]` из этого виртуального хоста. Если перед Nginx работает ещё один прокси, отдельно настройте доверенные адреса для real IP. Заголовок Origin клиента передаётся приложению, а адрес для лимитов Nginx устанавливает из `$remote_addr`. [Проксирование WebSocket в Nginx](https://nginx.org/en/docs/http/websocket.html)

1. Проверьте `curl -fsS -i https://hat.tiersall.com/healthz` и загрузку игры в обычной вкладке. В DevTools запрос к `wss://hat.tiersall.com/ws` должен получить `101`. Диагностические маршруты `/probe` и `/ws/echo` закрыты этим виртуальным хостом.
2. На тестовой доске определите точные HTTPS origins всех родительских фреймов. Добавьте их в `frame-ancestors` только этого виртуального хоста, сохранив `'self'`. До этой настройки шаблон разрешает встраивание лишь на собственном origin. Проверьте ответ через `curl -I`, включая отсутствие конфликтующего заголовка `X-Frame-Options`. Выполните `nginx -t` и reload. [Разрешённые предки iframe](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/frame-ancestors) · [Встраивание в Holst](https://help.holst.so/article/28111)
3. В режиме embed откройте доску в двух независимых браузерах, создайте комнату и войдите по коду. Проверьте выдачу слова по ролям, обмен WebSocket, перезагрузку iframe и восстановление сессии. Origin WebSocket должен оставаться `https://hat.tiersall.com`. Если sandbox формирует `Origin: null`, проверьте режим встраивания Holst и используйте самостоятельную вкладку до подтверждения совместимости.
4. Проверьте Tiersall и Saxbot после запуска, использование памяти и диска, а также состояние и логи проекта.

```sh
tag=$(sudo head -n 1 /opt/the-hat/deployment-state)
sudo env IMAGE_TAG="$tag" docker compose -f /opt/the-hat/compose.yaml ps app
sudo env IMAGE_TAG="$tag" docker compose -f /opt/the-hat/compose.yaml logs --tail 100 app
```

## Обновление, откат и очистка

Скрипт принимает SHA через stdin, загружает образ, запускает только сервис `app` и ждёт успешного healthcheck. Затем проверяет тот же endpoint через локальный Nginx с проверкой TLS для `hat.tiersall.com`. При неудачном обновлении он пытается вернуть предыдущий работающий образ. После успеха активный и один предыдущий SHA сохраняются в `/opt/the-hat/deployment-state`. Очистка ограничена SHA-тегами этого репозитория и бесхозными образами с меткой The Hat. Удаление идёт без `--force`. Контейнеры, образы и тома других приложений в этот процесс не входят.

После согласования для ручного отката администратор передаёт полный SHA ранее опубликованного образа.

```sh
printf '%s\n' '<полный SHA>' | sudo /opt/the-hat/deploy.sh
```

Чтобы остаться на версии после отката, выключите `PRODUCTION_DEPLOY_ENABLED` до готовности следующего обновления. При первом запуске откатывать ещё некуда. В этом случае проверьте статус и логи только сервиса The Hat.
