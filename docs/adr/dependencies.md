# Зависимости

| Крейт | Где | Зачем |
|---|---|---|
| `anyhow` | `xtask` | Ошибки бинарника с контекстом |
| `ra-ap-rustc_lexer` | `xtask` | Лексер rustc: находит комментарии и не путает их со строками |
| `syn`, `proc-macro2` | `xtask` | Разбор Rust для проверки имён тестов и номеров строк |
| `serde`, `serde_json` | `xtask` | Чтение фактов об отчёте из `typst eval` |
| `walkdir` | `xtask` | Обход исходников |
| `thiserror` | `road-graph` | Типизированные ошибки библиотечного ядра |
| `proptest` | `road-graph` (dev) | Property-тесты инвариантов времени, FIFO и CSR-графа |
| `num-rational`, `num-bigint`, `num-traits` | `road-graph` (dev) | Независимый точный рациональный эталон для проверки интерполяции TTF (ADR 0001) |
