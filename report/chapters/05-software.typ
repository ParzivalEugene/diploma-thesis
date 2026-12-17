#import "@preview/cetz:0.3.4"
#import "../lib/sources.typ": src
#import "../lib/template.typ": gost-table

= Использование методов и средств информационных технологий

== Выбор ИТ-инструментария и характеристики платформы

Выбор инструментов разработки подчиняется балансу трудоёмкости и требований к скорости горячего цикла маршрутизации, воспроизводимости замеров и наглядности демонстрации. Ядро алгоритмов, импорт геоданных, стенд бенчмарков и сервер визуализации реализованы на языке Rust 1.100.1 (редакция 2024). В отличие от Python, интерпретатор которого на порядки искажает миллисекундные запросы A\*, Rust компилируется в машинный код уровня C++ (профиль bench-final: fat LTO, одна единица генерации кода, немедленное завершение при панике). Система владения и запрет небезопасного кода (unsafe\_code = deny) устраняют ошибки работы с памятью без сборщика мусора и непредсказуемых пауз при замерах, а Cargo.lock фиксирует версии зависимостей.

Вычислительное ядро (CSR-граф, кусочно-линейные FIFO-функции, TD-Dijkstra, TD-ALT, сжатие CH и CH-Potentials) написано без сторонних графовых библиотек для полного контроля раскладки памяти и исключения выделений на горячем пути; внешние крейты закрывают инфраструктуру и тестирование (таблица @tab-stack) под контролем cargo deny.

#[
  #set text(size: 9.5pt, hyphenate: true)
  #gost-table(
    columns: (1.05fr, 1.35fr, 1.8fr),
    align: (left, left, left),
    caption: [Информационно-технологический стек программного комплекса],
    label-name: "tab-stack",
    header: (
      [Подсистема],
      [Инструменты и крейты],
      [Обоснование выбора],
    ),
    [Ядро и алгоритмы (7 сем.)],
    [Rust 1.100.1, thiserror; тесты: proptest, num-rational],
    [Нативная скорость, 16-байтный Ttf, EpochTable без выделений, проверка FIFO на рациональном эталоне],
    [Импорт и калибровка],
    [osmpbf, parqour, ureq, sha2, crc32fast],
    [Потоковое чтение OSM PBF, HTTP Range-загрузка столбцов Parquet без скачивания 29,2 ГБ, хэш-контроль],
    [Стенд и качество кода],
    [clap, anyhow, serde, serde\_json, xtask, nextest, cargo-deny],
    [Воспроизводимые замеры с манифестом, автопроверка кода и нормоконтроля отчёта],
    [Веб-визуализатор],
    [axum, tokio, tower-http, MapLibre GL JS 4.7.1],
    [Асинхронный HTTP API поверх готовых кэшей, отрисовка маршрута и облака поиска без тяжёлых сборщиков],
    [Отчёт и документация],
    [Typst 0.15.1, CeTZ 0.3.4, Vale],
    [Прямое чтение CSV/JSON из results/ в графики и таблицы, строгий контроль стиля текста],
    [Расширение (8 сем., ВКР)],
    [PyTorch, PyTorch Geometric (PyG)],
    [Офлайн-обучение GraphSAGE/GAT на GPU с бинарным экспортом эмбеддингов и весов скорера в Rust],
  )
]

Для 8-го семестра (ВКР) обучение графового энкодера вынесено в PyTorch и PyTorch Geometric, а инференс скорера идёт на Rust по бинарным эмбеддингам и весам, в согласии с выводами Google Maps #src("derrowpinion2021") и city-traffic-L #src("velikonivtsev2025") о невозможности прямого запуска GNN в цикле запроса. Замеры выполнены на станции Apple M5 Pro, macOS 26.7.3 (arm64), rustc 1.100.1 (20ddd0171 от 25.11.2026), профиль bench-final; параметры среды, хэши данных и git SHA фиксируются в results/moscow-v1/manifest.json.

== Архитектурный концепт программного комплекса

Комплекс организован как рабочее пространство Cargo из шести крейтов с однонаправленным графом зависимостей (рисунок @fig-arch). Крейт road-graph реализует раздельные типы Timestamp и Duration (ADR 0001), 16-байтный тип Ttf (встроенный Constant и кусочно-линейный массив с кэшем min\_weight и max\_weight), таблицу EpochTable со сбросом за $O(1)$ и мультиграф RoadGraph в прямом и обратном CSR.

Крейт network-import читает Moscow.osm.pbf (BBBike), сжимает 2-валентные узлы кривизны с выносом полилиний в ArcGeometry (ADR 0002), выделяет наибольшую SCC алгоритмом Тарьяна и калибрует FIFO-профили по выборке city-traffic-L через HTTP Range (parqour, ADR 0003). Снимок moscow.snapshot защищён CRC32 и привязан к SHA-256 исходников.

Крейт routing объединяет TD-Dijkstra, TD-ALT (farthest и random) и CH-Potentials за интерфейсом TdRouter. Расширение TracedTdRouter параметризовано приёмником SearchSpaceSink: в бенчмарке подставляется NoopSink с нулевыми накладными расходами, а в сервере — VecSink для записи раскрытых вершин. Индексы AltIndex и ChIndex кэшируются на диске с проверкой SHA-256 снимка. Ключевые фрагменты исходного кода вынесены в приложение А.

Стенд harness выполняет прогрев, замеры по рангам Дейкстры и четырём срезам суток, независимую проверку verify\_route вне таймера и экспорт в results/moscow-v1/. Сервер server (axum) обслуживает /api/info, /api/compare и /api/shift для статичного интерфейса web/ на MapLibre GL JS (выбор A и B, пресеты Москвы, ползунок времени суток, маршруты и облака поиска). Пунктирный контур на рисунке @fig-arch показывает точки расширения 8-го семестра: CCH/TCH/CATCHUp в routing и бинарный импорт эмбеддингов GNN с конформным скорером поверх CH-Potentials без смены формата снимка и веб-интерфейса.

#figure(
  kind: image,
  caption: [Архитектурный концепт программного комплекса маршрутизации],
  {
    set text(font: "Times New Roman", size: 8.5pt)
    set par(
      leading: 0.32em,
      spacing: 0.2em,
      first-line-indent: 0pt,
      justify: false,
    )
    cetz.canvas(length: 1cm, {
      import cetz.draw: *

      let box-fill = rgb("#f6f8fa")
      let core-fill = rgb("#eef4fb")
      let ext-fill = rgb("#fdf6ec")
      let edge-stroke = 0.75pt + rgb("#2c3e50")
      let core-stroke = 0.9pt + rgb("#1f4e79")
      let ext-stroke = (
        paint: rgb("#8a5a18"),
        thickness: 0.85pt,
        dash: "dashed",
      )
      let arrow-style = (
        mark: (end: ">", size: 0.14),
        stroke: 0.75pt + rgb("#2c3e50"),
      )

      let node(x, y, w, h, title, sub, fill: box-fill, stroke: edge-stroke) = {
        rect(
          (x - w / 2, y - h / 2),
          (x + w / 2, y + h / 2),
          fill: fill,
          stroke: stroke,
          radius: 0.08,
        )
        content((x, y), block(width: (w - 0.25) * 1cm, align(center)[
          #text(size: 8.5pt, weight: "bold")[#title]
          #if sub != none [ #v(0.18em) #text(size: 7.8pt)[#sub] ]
        ]))
      }

      content((8.0, 9.75), text(
        size: 9.2pt,
        weight: "bold",
      )[Конвейер данных и снимок сети (7-й семестр)])
      node(
        2.3,
        8.65,
        4.3,
        1.3,
        [Исходные данные],
        [Moscow.osm.pbf (BBBike) \ city-traffic-L (HTTP Range)],
      )
      node(
        7.9,
        8.65,
        4.7,
        1.3,
        [network-import],
        [Сжатие 2-вал. узлов, SCC \ Калибровка FIFO-профилей],
      )
      node(
        13.5,
        8.65,
        4.4,
        1.3,
        [moscow.snapshot],
        [CSR-граф + ArcGeometry \ 178 138 верш., 414 177 дуг],
      )

      line((4.45, 8.65), (5.55, 8.65), ..arrow-style)
      line((10.25, 8.65), (11.3, 8.65), ..arrow-style)

      rect(
        (0.15, 3.65),
        (15.85, 7.45),
        fill: none,
        stroke: (paint: rgb("#1f4e79"), thickness: 0.7pt),
        radius: 0.1,
      )
      content((8.0, 7.12), text(
        size: 9.2pt,
        weight: "bold",
      )[Вычислительное ядро на Rust 1.100.1 (7-й семестр)])

      node(
        2.65,
        5.35,
        4.4,
        2.5,
        [road-graph],
        [Timestamp / Duration (f64) \ Ttf (Constant / Piecewise) \ fifoize\_up / fifoize\_down \ EpochTable $O(1)$, RoadGraph],
        fill: core-fill,
        stroke: core-stroke,
      )
      node(
        8.15,
        5.35,
        5.4,
        2.5,
        [routing (TdRouter / Traced)],
        [TD-Dijkstra (эталон) \ TD-ALT (ALT-F8, F16, R16) \ CH + CH-Potentials (0~% ошибки) \ verify\_route, кэши индексов],
        fill: core-fill,
        stroke: core-stroke,
      )
      node(
        13.55,
        6.02,
        4.0,
        1.15,
        [harness (стенд)],
        [Ранги $2^(10) dots 2^(17)$, 4 среза \ results/moscow-v1/],
        fill: box-fill,
        stroke: edge-stroke,
      )
      node(
        13.55,
        4.62,
        4.0,
        1.25,
        [server (axum) + web/],
        [/api/info, /compare, /shift \ MapLibre GL JS: SearchSpace],
        fill: box-fill,
        stroke: edge-stroke,
      )

      line((13.5, 8.0), (13.5, 7.62), (2.65, 7.62), (2.65, 6.6), ..arrow-style)
      line((4.85, 5.35), (5.45, 5.35), ..arrow-style)
      line((10.85, 5.95), (11.55, 5.95), ..arrow-style)
      line((10.85, 4.65), (11.55, 4.65), ..arrow-style)

      rect(
        (0.15, 0.15),
        (15.85, 3.15),
        fill: ext-fill,
        stroke: ext-stroke,
        radius: 0.1,
      )
      content((8.0, 2.84), text(
        size: 9.2pt,
        weight: "bold",
      )[Контур расширения 8-го семестра (ВКР)])

      node(
        3.35,
        1.4,
        5.7,
        1.9,
        [Иерархическая ветка (Rust)],
        [CCH (вложенные сечения, кастом.) \ TCH и CATCHUp (распаковка TTF) \ Аппроксимация TTF с допуском $epsilon$],
        fill: white,
        stroke: ext-stroke,
      )
      node(
        9.95,
        1.4,
        5.4,
        1.9,
        [Офлайн-GNN (PyTorch / PyG)],
        [GraphSAGE / GAT на графе дорог \ Обучение с pinball loss $rho_gamma$ \ Экспорт эмбеддингов $Z$ и весов $theta$],
        fill: white,
        stroke: ext-stroke,
      )
      node(
        14.3,
        1.4,
        2.65,
        1.9,
        [Скорер],
        [$phi_theta$ поверх CH \ Конформный \ сдвиг $hat(q)_(1 - alpha)$],
        fill: white,
        stroke: ext-stroke,
      )

      line((12.65, 1.4), (12.97, 1.4), ..arrow-style)
      line((3.35, 2.35), (3.35, 3.4), (7.5, 3.4), (7.5, 4.1), ..arrow-style)
      line((14.3, 2.35), (14.3, 3.4), (9.0, 3.4), (9.0, 4.1), ..arrow-style)
    })
  },
) <fig-arch>
