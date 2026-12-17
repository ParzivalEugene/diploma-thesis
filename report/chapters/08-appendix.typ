#import "../lib/template.typ": appendix, gost-table

#let slice-code(path, start-line, end-line, dedent: 0) = {
  let raw-lines = read(path).split("\n").slice(start-line - 1, end-line)
  let trimmed = raw-lines.map(l => {
    if dedent > 0 and l.len() >= dedent and l.slice(0, dedent).trim() == "" {
      l.slice(dedent)
    } else {
      l
    }
  })
  trimmed.join("\n")
}

#let listing(title, code) = {
  block(above: 0.9em, below: 0.35em, sticky: true)[
    #set par(first-line-indent: 0pt, leading: 0.45em, justify: false)
    #text(size: 12pt)[#title]
  ]
  block(
    width: 100%,
    inset: (x: 6pt, y: 5pt),
    stroke: 0.45pt + rgb("#888888"),
    fill: rgb("#fafafa"),
    breakable: true,
  )[
    #set par(first-line-indent: 0pt, leading: 0.35em, justify: false)
    #show raw: set text(font: "Courier New", size: 9pt, fill: black)
    #raw(code, block: true, lang: none)
  ]
}

#let manifest = json("/results/moscow-v1/manifest.json")
#let summary = json("/results/moscow-v1/summary.json")
#let prep-rows = csv(
  "/results/moscow-v1/preprocessing.csv",
  row-type: dictionary,
)
#let tod-rows = csv("/results/moscow-v1/time_of_day.csv", row-type: dictionary)
#let rank-rows = csv("/results/moscow-v1/ranks.csv", row-type: dictionary)

#let fmt-int(n) = {
  let s = str(calc.round(n))
  let out = ()
  let len = s.len()
  for (i, ch) in s.clusters().enumerate() {
    out.push(ch)
    let rem = len - i - 1
    if rem > 0 and calc.rem(rem, 3) == 0 {
      out.push("\u{00A0}")
    }
  }
  out.join("")
}

#let fmt-ru(val, digits: 2) = {
  let scale = calc.pow(10, digits)
  let rounded = calc.round(val * scale)
  let whole = calc.quo(int(rounded), int(scale))
  let frac = calc.rem(int(rounded), int(scale))
  if digits == 0 {
    fmt-int(whole)
  } else {
    let frac-str = str(calc.abs(frac))
    while frac-str.len() < digits {
      frac-str = "0" + frac-str
    }
    fmt-int(whole) + "," + frac-str
  }
}

#let alg-short(alg) = (
  td_dijkstra: "TD-Dijkstra",
  td_alt_f8: "TD-ALT-F8",
  td_alt_f16: "TD-ALT-F16",
  td_alt_r16: "TD-ALT-R16",
  td_ch_potentials: "CH-Potentials",
).at(alg)

#let split-hash(h) = {
  text(font: "Courier New", size: 8.5pt)[#h.slice(0, 32) \ #h.slice(32)]
}

#appendix("А", [Ключевые фрагменты исходного кода программного комплекса])[

  В приложении приведены пять фрагментов исходного кода на языке Rust 1.100.1 из крейтов road-graph и routing, реализующих интерполяцию и коррекцию FIFO-функций времени проезда, эталонный алгоритм TD-Dijkstra, эвристику ориентиров ALT, ленивые потенциалы иерархии сжатий CH-Potentials и цикл маршрутного запроса.

  #listing(
    [Листинг А.1 – Вычисление TTF и направленная коррекция FIFO вверх (crates/road-graph/src/ttf.rs)],
    slice-code("/crates/road-graph/src/ttf.rs", 60, 78, dedent: 4)
      + "\n\n"
      + slice-code("/crates/road-graph/src/ttf.rs", 158, 177),
  )

  #listing(
    [Листинг А.2 – Эталонный запрос TD-Dijkstra (crates/routing/src/dijkstra.rs)],
    slice-code("/crates/routing/src/dijkstra.rs", 32, 96, dedent: 4)
      + "\n\n"
      + slice-code("/crates/routing/src/dijkstra.rs", 99, 108),
  )

  #listing(
    [Листинг А.3 – Вычисление нижней границы ALT (crates/routing/src/landmarks.rs)],
    slice-code("/crates/routing/src/landmarks.rs", 77, 119, dedent: 4),
  )

  #listing(
    [Листинг А.4 – Ленивый расчёт потенциала CH-Potentials (crates/routing/src/ch_potentials.rs)],
    slice-code("/crates/routing/src/ch_potentials.rs", 91, 144, dedent: 4),
  )

  #listing(
    [Листинг А.5 – Цикл поиска TD-A\* с потенциалами CH (crates/routing/src/ch_potentials.rs)],
    slice-code("/crates/routing/src/ch_potentials.rs", 178, 250, dedent: 4)
      + "\n\n"
      + slice-code("/crates/routing/src/ch_potentials.rs", 253, 262),
  )
]

#appendix("Б", [Полные таблицы экспериментальных замеров и манифест прогона])[

  Ниже приведены полные протокольные материалы прогона стенда harness на снимке дорожной сети Москвы (каталог results/moscow-v1/): реквизиты среды и контрольные суммы (таблица @tab-app-manifest), показатели предобработки и памяти индексов (таблица @tab-app-prep), результаты по четырём срезам суток на 500 спаренных парах (таблица @tab-app-tod) и полная таблица стратификации по рангам Дейкстры $2^(10) dots 2^(17)$ (таблица @tab-app-ranks).

  #[
    #set text(size: 9.5pt, hyphenate: true)
    #gost-table(
      columns: (1.25fr, 2.35fr),
      align: (left, left),
      caption: [Манифест и итоги верификации прогона results/moscow-v1/],
      label-name: "tab-app-manifest",
      header: ([Параметр], [Значение]),
      [Коммит git (git\_sha / git\_dirty)],
      [#text(font: "Courier New", size: 8.5pt)[#manifest.git_sha] (чистое дерево: #if manifest.git_dirty [нет] else [да])],
      [Компилятор и профиль сборки],
      [#manifest.rustc_version\; профиль #manifest.profile],
      [Аппаратная платформа и ОС],
      [#manifest.cpu_model\; #manifest.os_version],
      [Снимок дорожной сети],
      [#manifest.snapshot_name\; CRC32: #manifest.snapshot_crc32\; seed: #manifest.snapshot_seed],
      [SHA-256 moscow.snapshot],
      [#split-hash(manifest.snapshot_sha256)],
      [SHA-256 yandex-calibration.json],
      [#split-hash(manifest.calibration_sha256)],
      [SHA-256 Moscow.osm.pbf],
      [#split-hash(manifest.osm_sha256)],
      [Параметры графа Москвы],
      [#fmt-int(manifest.node_count) вершин; #fmt-int(manifest.arc_count) дуг; #fmt-int(manifest.dynamic_arc_count) динамических (#fmt-ru(manifest.dynamic_arc_share_pct, digits: 2)~%)],
      [Объём выборки и дата прогона],
      [Предобр.: #manifest.prep_repeats повт.; ранги: #manifest.rank_queries_per_rank пар; сутки: #manifest.tod_queries_per_slice пар; UTC #manifest.timestamp_utc],
      [Верификация verify\_route],
      [Эталон: #fmt-int(summary.verification.baseline_verified_queries)\; ускоренных: #fmt-int(summary.verification.verified_queries)\; макс. расхождение: #fmt-ru(summary.verification.max_arrival_diff_ms, digits: 1) мс; ошибок: #summary.verification.failed_checks],
    )
  ]

  #[
    #set text(size: 9pt, hyphenate: true)
    #gost-table(
      columns: (1.1fr, 0.7fr, 0.8fr, 0.8fr, 0.8fr, 0.85fr, 0.9fr, 0.85fr),
      align: (left, center, right, right, right, right, right, right),
      caption: [Полные показатели предобработки и памяти индексов (5 прогонов)],
      label-name: "tab-app-prep",
      header: (
        [Индекс],
        [Повт.],
        [Мед., мс],
        [Мин., мс],
        [Макс., мс],
        [Средн., мс],
        [Память, МиБ],
        [Шорткаты / ориент.],
      ),
      ..prep-rows
        .map(r => (
          [#r.index_name],
          [#r.repeats],
          [#fmt-ru(float(r.median_ms), digits: 2)],
          [#fmt-ru(float(r.min_ms), digits: 2)],
          [#fmt-ru(float(r.max_ms), digits: 2)],
          [#fmt-ru(float(r.mean_ms), digits: 2)],
          [#fmt-ru(float(r.memory_mib), digits: 2)],
          [#if int(r.shortcuts) > 0 {
            fmt-int(int(r.shortcuts)) + " шортк."
          } else { r.landmarks + " ориент." }],
        ))
        .flatten(),
    )
  ]

  #[
    #set text(size: 8.5pt, hyphenate: true)
    #gost-table(
      columns: (
        0.65fr,
        1.25fr,
        0.72fr,
        0.72fr,
        0.72fr,
        0.72fr,
        0.9fr,
        0.95fr,
        0.75fr,
        0.75fr,
      ),
      align: (
        center,
        left,
        right,
        right,
        right,
        right,
        right,
        right,
        right,
        right,
      ),
      caption: [Полные результаты замеров по четырём срезам суток (500 пар на срез)],
      label-name: "tab-app-tod",
      header: (
        [Срез],
        [Алгоритм],
        [p50, мс],
        [p95, мс],
        [p99, мс],
        [Ср., мс],
        [Раскр. p50],
        [Релакс. p50],
        [Уск. t],
        [Сокр. V],
      ),
      ..tod-rows
        .map(r => (
          [#r.slice],
          [#alg-short(r.algorithm)],
          [#fmt-ru(float(r.p50_ms), digits: 3)],
          [#fmt-ru(float(r.p95_ms), digits: 2)],
          [#fmt-ru(float(r.p99_ms), digits: 2)],
          [#fmt-ru(float(r.mean_ms), digits: 2)],
          [#fmt-ru(float(r.settled_p50), digits: 1)],
          [#fmt-ru(float(r.relaxed_p50), digits: 1)],
          [#fmt-ru(float(r.speedup_time_p50), digits: 2)x],
          [#fmt-ru(float(r.speedup_settled_p50), digits: 2)x],
        ))
        .flatten(),
    )
  ]

  #[
    #set text(size: 8pt, hyphenate: true)
    #gost-table(
      columns: (
        0.6fr,
        0.55fr,
        1.25fr,
        0.72fr,
        0.72fr,
        0.72fr,
        0.72fr,
        0.9fr,
        0.95fr,
        0.75fr,
        0.75fr,
      ),
      align: (
        center,
        center,
        left,
        right,
        right,
        right,
        right,
        right,
        right,
        right,
        right,
      ),
      caption: [Полные результаты стратификации по рангам Дейкстры (200 пар на ранг)],
      label-name: "tab-app-ranks",
      header: (
        [Срез],
        [Ранг],
        [Алгоритм],
        [p50, мс],
        [p95, мс],
        [p99, мс],
        [Ср., мс],
        [Раскр. p50],
        [Релакс. p50],
        [Уск. t],
        [Сокр. V],
      ),
      ..rank-rows
        .map(r => (
          [#r.slice],
          [$2^(#r.rank_exp)$],
          [#alg-short(r.algorithm)],
          [#fmt-ru(float(r.p50_ms), digits: 3)],
          [#fmt-ru(float(r.p95_ms), digits: 2)],
          [#fmt-ru(float(r.p99_ms), digits: 2)],
          [#fmt-ru(float(r.mean_ms), digits: 2)],
          [#fmt-ru(float(r.settled_p50), digits: 1)],
          [#fmt-ru(float(r.relaxed_p50), digits: 1)],
          [#fmt-ru(float(r.speedup_time_p50), digits: 2)x],
          [#fmt-ru(float(r.speedup_settled_p50), digits: 2)x],
        ))
        .flatten(),
    )
  ]
]
