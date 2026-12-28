# Breakwater · Tick Lab для Windows x64

Дополнение к [Alpha 3](https://github.com/ganklod8900-tech/csgame/releases/tag/v0.1.0-alpha.3). Здесь используется выделенный сервер Alpha 3 с картой Caldera 07. Версия и сетевой протокол сервера остались прежними.

| Файл | Назначение |
| --- | --- |
| [Breakwater-TickLab.zip](Breakwater-TickLab.zip) | [Проверить SHA-256](Breakwater-TickLab.zip.sha256) · Распакуйте папку TickLab рядом с breakwater-server.exe в копии игры или сервера |
| [Breakwater-win64-server-TickLab.zip](Breakwater-win64-server-TickLab.zip) | [Проверить SHA-256](Breakwater-win64-server-TickLab.zip.sha256) · Весь сервер вместе с инструментами |
| [Клиент Alpha 3](https://raw.githubusercontent.com/ganklod8900-tech/csgame/9c13a0d53fbf4e57fe3391823bfc559e3cb7ff26/Breakwater-win64.zip) | [Проверить SHA-256](https://raw.githubusercontent.com/ganklod8900-tech/csgame/9c13a0d53fbf4e57fe3391823bfc559e3cb7ff26/Breakwater-win64.zip.sha256) · Полная игровая сборка с клиентом, сервером и редактором |

## Использование

Откройте **TickLab/TickLab.html**. Сначала отображается архивный пример. Для собственного замера запустите **TickLab/Measure64.cmd** или **TickLab/Measure128.cmd** на компьютере с сервером. Дождитесь завершения матча и выберите полученный JSON из **user/checks** кнопкой «Открыть отчёт». Каждый запуск использует новое имя файла. Чтобы видеть результаты сетевой игры с людьми, проведите матч через **MatchSetup.html** и **Room/Host.cmd**. Используйте доверенную локальную сеть.

Прогон с ботами выполняется на локальном адресе со случайным портом. Он показывает, успевает ли симуляция сервера обработать тики. Для оценки сети нужны подключённые клиенты. Частоту кадров на видеокарте этот тест не измеряет.

## Статус проверки

Экспериментальное дополнение без цифровой подписи. Исходный сервер прошёл проверку под Wine при выпуске Alpha 3. Логика Tick Lab проверена на отчётах восьми матчей. В новых архивах проверена структура ZIP и сохранность исходных файлов. Новые командные файлы и интерфейс требуют проверки на Windows.

[Руководство](https://github.com/ganklod8900-tech/csgame/blob/73ab32f2e4b4e4f1033c6243d8a7b0f7d31f890b/docs/TICK_LAB.md) · [Сборка архивов](https://github.com/ganklod8900-tech/csgame/blob/73ab32f2e4b4e4f1033c6243d8a7b0f7d31f890b/tools/windows/tick_kit.mjs) · [Исходники сервера](https://github.com/ganklod8900-tech/csgame/tree/168ffb5f07cc89d742fbdca3776034559762ba8c/game/server)
