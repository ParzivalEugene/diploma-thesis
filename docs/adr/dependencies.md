# Зависимости

| Крейт | Где | Зачем |
|---|---|---|
| `anyhow` | `xtask` | Ошибки бинарника с контекстом |
| `ra-ap-rustc_lexer` | `xtask` | Лексер rustc: находит комментарии и не путает их со строками |
| `syn`, `proc-macro2` | `xtask` | Разбор Rust для проверки имён тестов и номеров строк |
| `walkdir` | `xtask` | Обход исходников |
| `thiserror` | `road-graph`, `routing` | Типизированные ошибки библиотечного ядра |
| `proptest` | `road-graph`, `routing` (dev) | Property-тесты инвариантов времени, FIFO, CSR-графа и дифференциальной сверки алгоритмов |
| `serde`, `serde_json` | `xtask`, `routing` (dev) | Чтение фактов об отчёте из `typst eval` и золотых графов из `tests/fixtures/` |
| `num-rational`, `num-bigint`, `num-traits` | `road-graph` (dev) | Независимый точный рациональный эталон для проверки интерполяции TTF (ADR 0001) |
