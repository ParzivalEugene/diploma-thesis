# Зависимости

| Крейт | Где | Зачем |
|---|---|---|
| `anyhow` | `xtask`, `network-import` (bin), `harness` (bin), `server` (bin) | Ошибки бинарников с контекстом |
| `ra-ap-rustc_lexer` | `xtask` | Лексер rustc: находит комментарии и не путает их со строками |
| `syn`, `proc-macro2` | `xtask` | Разбор Rust для проверки имён тестов и номеров строк |
| `walkdir` | `xtask` | Обход исходников |
| `thiserror` | `road-graph`, `routing`, `network-import`, `harness`, `server` | Типизированные ошибки библиотечного ядра, импорта, стенда замеров и HTTP API |
| `proptest` | `road-graph`, `routing`, `network-import` (dev) | Property-тесты инвариантов времени, FIFO, CSR-графа и дифференциальной сверки алгоритмов |
| `serde`, `serde_json` | `xtask`, `network-import`, `harness`, `server`, `routing` (dev) | Чтение фактов об отчёте из `typst eval`, золотых графов, JSON-артефакта калибровки `yandex-calibration.json`, экспорта результатов `results/` и HTTP JSON API |
| `num-rational`, `num-bigint`, `num-traits` | `road-graph` (dev) | Независимый точный рациональный эталон для проверки интерполяции TTF (ADR 0001) |
| `osmpbf` | `network-import` | Потоковое чтение бинарных выгрузок OpenStreetMap (`.osm.pbf`) |
| `parqour` | `network-import` | Чистый Rust sans-IO декодер Apache Parquet с чтением выбранных столбцов по диапазонам байтов |
| `ureq` | `network-import` | Синхронный HTTP-клиент с системным TLS (`native-tls-no-default`) для HTTP Range-запросов к датасету Яндекса |
| `sha2` | `network-import` | Вычисление контрольных хэшей SHA-256 исходных выгрузок и снимка `NetworkSnapshot` (ADR 0002) |
| `crc32fast` | `network-import` | Проверка целостности CRC32 бинарной полезной нагрузки `NetworkSnapshot` |
| `clap` | `network-import` (bin), `harness` (bin), `server` (bin) | Разбор аргументов командной строки утилит `network-import`, `harness` и `server` |
| `tempfile` | `network-import` (dev), `harness` (dev), `server` (dev) | Изолированные временные каталоги для тестов снимков, замеров, кэшей и статики |
| `axum` | `server` | Минималистичный HTTP-роутер и JSON-экстракторы для API визуализатора маршрутов |
| `tokio` | `server` | Асинхронная среда выполнения сетевого сервера (`TcpListener`, `oneshot`, сигналы завершения) |
| `tower-http` | `server` | Раздача статичного фронтенда `web/` через `ServeDir` и `ServeFile` |
| `tower`, `http-body-util` | `server` (dev) | Интеграционные тесты HTTP-роутера через `ServiceExt::oneshot` без привязки TCP-порта |
