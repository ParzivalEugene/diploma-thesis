# Зависимости

| Крейт | Где | Зачем |
|---|---|---|
| `anyhow` | `xtask`, `network-import` (bin) | Ошибки бинарников с контекстом |
| `ra-ap-rustc_lexer` | `xtask` | Лексер rustc: находит комментарии и не путает их со строками |
| `syn`, `proc-macro2` | `xtask` | Разбор Rust для проверки имён тестов и номеров строк |
| `walkdir` | `xtask` | Обход исходников |
| `thiserror` | `road-graph`, `routing`, `network-import` | Типизированные ошибки библиотечного ядра и импорта |
| `proptest` | `road-graph`, `routing`, `network-import` (dev) | Property-тесты инвариантов времени, FIFO, CSR-графа и дифференциальной сверки алгоритмов |
| `serde`, `serde_json` | `xtask`, `network-import`, `routing` (dev) | Чтение фактов об отчёте из `typst eval`, золотых графов и JSON-артефакта калибровки `yandex-calibration.json` |
| `num-rational`, `num-bigint`, `num-traits` | `road-graph` (dev) | Независимый точный рациональный эталон для проверки интерполяции TTF (ADR 0001) |
| `osmpbf` | `network-import` | Потоковое чтение бинарных выгрузок OpenStreetMap (`.osm.pbf`) |
| `parqour` | `network-import` | Чистый Rust sans-IO декодер Apache Parquet с чтением выбранных столбцов по диапазонам байтов |
| `ureq` | `network-import` | Синхронный HTTP-клиент с системным TLS (`native-tls-no-default`) для HTTP Range-запросов к датасету Яндекса |
| `sha2` | `network-import` | Вычисление контрольных хэшей SHA-256 исходных выгрузок и снимка `NetworkSnapshot` (ADR 0002) |
| `crc32fast` | `network-import` | Проверка целостности CRC32 бинарной полезной нагрузки `NetworkSnapshot` |
| `clap` | `network-import` (bin) | Разбор аргументов командной строки утилиты `network-import` |
| `tempfile` | `network-import` (dev) | Изолированные временные каталоги для тестов сохранения и загрузки снимков |
