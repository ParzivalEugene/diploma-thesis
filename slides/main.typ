#import "@preview/touying:0.8.0": *
#import "@preview/cetz:0.3.4"

// ============================================================================
// Прямое чтение результатов экспериментов (единственный источник чисел)
// ============================================================================
#let manifest = json("/results/moscow-v1/manifest.json")
#let route-shifts = json("/results/moscow-v1/route_shifts.json")
#let summary = json("/results/moscow-v1/summary.json")
#let prep-rows = csv(
  "/results/moscow-v1/preprocessing.csv",
  row-type: dictionary,
)
#let rank-rows = csv("/results/moscow-v1/ranks.csv", row-type: dictionary)
#let tod-rows = csv("/results/moscow-v1/time_of_day.csv", row-type: dictionary)

// ============================================================================
// Утилиты форматирования чисел и выборки из CSV/JSON
// ============================================================================
#let fmt-int(n) = {
  let s = str(calc.round(n))
  let chars = s.clusters()
  let len = chars.len()
  let out = ()
  for (i, ch) in chars.enumerate() {
    let rem = len - i
    if i > 0 and calc.rem(rem, 3) == 0 {
      out.push("\u{202F}")
    }
    out.push(ch)
  }
  out.join()
}

#let fmt-dec(v, digits: 1) = {
  let factor = calc.pow(10, digits)
  let scaled = int(calc.round(float(v) * factor))
  let neg = scaled < 0
  let abs-val = if neg { -scaled } else { scaled }
  let whole = calc.quo(abs-val, int(factor))
  let frac = calc.rem(abs-val, int(factor))
  let sign = if neg { "−" } else { "" }
  if digits == 0 {
    sign + fmt-int(whole)
  } else {
    let frac-str = str(frac)
    while frac-str.len() < digits {
      frac-str = "0" + frac-str
    }
    sign + fmt-int(whole) + "," + frac-str
  }
}

#let fmt-x(v, digits: 1) = fmt-dec(v, digits: digits) + "×"

#let find-prep(algo) = prep-rows.find(r => r.algorithm == algo)
#let find-rank(slice, exp, algo) = rank-rows.find(r => (
  r.slice == slice and int(r.rank_exp) == exp and r.algorithm == algo
))
#let find-tod(slice, algo) = tod-rows.find(r => (
  r.slice == slice and r.algorithm == algo
))
#let find-shift(base, target) = route-shifts.comparisons.find(c => (
  c.base_slice == base and c.target_slice == target
))

// Предвычисленные ссылки на ключевые строки
#let shift-0830 = find-shift("03:00", "08:30")
#let shift-1830 = find-shift("03:00", "18:30")
#let prep-f8 = find-prep("td_alt_f8")
#let prep-f16 = find-prep("td_alt_f16")
#let prep-r16 = find-prep("td_alt_r16")
#let prep-ch = find-prep("td_ch_potentials")
#let verif = summary.verification

// ============================================================================
// Фирменная палитра НИТУ «МИСИС» и единые цвета алгоритмов (как в web/)
// ============================================================================
#let misis-navy = rgb("#0a1e64")
#let misis-blue = rgb("#0541f0")
#let misis-cyan = rgb("#37ebff")
#let misis-slate = rgb("#505569")
#let ink = rgb("#0f172a")
#let muted = rgb("#475569")
#let soft = rgb("#64748b")
#let surface = rgb("#f8fafc")
#let surface-blue = rgb("#eff6ff")
#let surface-green = rgb("#ecfdf5")
#let surface-amber = rgb("#fff7ed")
#let border = rgb("#e2e8f0")
#let border-strong = rgb("#cbd5e1")

// Единые цвета алгоритмов с веб-визуализатором (web/styles.css)
#let col-dijk = rgb("#f97316")
#let col-alt = rgb("#2563eb")
#let col-alt8 = rgb("#0284c7")
#let col-ch = rgb("#059669")
#let col-peak = rgb("#dc2626")
#let col-ml = rgb("#6d28d9")

// ============================================================================
// Тема Touying 0.8.0 (16:9, светлая академическая палитра МИСиС)
// ============================================================================
#let misis-gradient = gradient.linear(
  misis-navy,
  misis-blue,
  misis-cyan,
  angle: 0deg,
)

#let slide-title-block(section, title) = {
  block(width: 100%, spacing: 0pt)[
    #box(width: 100%, height: 3.5pt, fill: misis-gradient)
    #pad(left: 1.4cm, right: 1.4cm, top: 0.44cm, bottom: 0.2cm)[
      #grid(
        columns: (1fr, auto),
        align: (bottom + left, bottom + right),
        [
          #text(
            size: 10pt,
            weight: "bold",
            fill: misis-blue,
            tracking: 0.08em,
            upper(section),
          )
          #v(0.12cm, weak: true)
          #text(size: 21.5pt, weight: "bold", fill: misis-navy, title)
        ],
        image("assets/misis-logo.svg", height: 0.72cm),
      )
      #v(0.18cm, weak: true)
      #line(length: 100%, stroke: 0.7pt + border)
    ]
  ]
}

#let slide-footer-block() = {
  pad(left: 1.4cm, right: 1.4cm, bottom: 0.4cm)[
    #line(length: 100%, stroke: 0.6pt + border)
    #v(0.14cm, weak: true)
    #grid(
      columns: (1fr, auto),
      align: (horizon + left, horizon + right),
      text(size: 10pt, fill: soft)[
        НИТУ «МИСИС» · Институт ИТКН · Кафедра инженерной кибернетики · НИР (7-й семестр)
      ],
      context {
        let cur = utils.slide-counter.get().first()
        let tot = utils.last-slide-counter.final().first()
        box(
          fill: surface-blue,
          stroke: 0.6pt + misis-blue.lighten(65%),
          radius: 99pt,
          inset: (x: 9pt, y: 2.5pt),
          text(size: 10.5pt, weight: "bold", fill: misis-navy)[#cur / #tot],
        )
      },
    )
  ]
}

#let content-slide(section: "", title: "", body) = touying-slide-wrapper(
  self => {
    let self = utils.merge-dicts(
      self,
      config-page(
        paper: "presentation-16-9",
        fill: white,
        margin: (top: 2.42cm, bottom: 1.24cm, left: 1.4cm, right: 1.4cm),
        header-ascent: 0pt,
        footer-descent: 0pt,
        header: align(top, slide-title-block(section, title)),
        footer: align(bottom, slide-footer-block()),
      ),
    )
    touying-slide(self: self, body)
  },
)

#let title-slide(body) = touying-slide-wrapper(self => {
  // Счётчик НЕ замораживаем: титульник — слайд 1 (без номера на экране), далее 2..12
  let self = utils.merge-dicts(
    self,
    config-page(
      paper: "presentation-16-9",
      fill: white,
      margin: 0pt,
      header: none,
      footer: none,
    ),
  )
  touying-slide(self: self, body)
})

#show: touying-slides.with(
  config-page(paper: "presentation-16-9", fill: white),
  config-info(
    title: [Алгоритм и программная реализация поиска оптимального маршрута в дорожной сети с динамически изменяющимися весами ребер],
    author: [Мичков Е.В.],
    institution: [НИТУ «МИСИС», ИТКН, Кафедра инженерной кибернетики],
    date: [2027],
  ),
)

// ============================================================================
// Базовая типографика (крупный читаемый шрифт ≥ 16 pt в теле)
// ============================================================================
#set text(
  font: ("PT Sans", "Helvetica Neue", "Arial"),
  size: 16pt,
  fill: ink,
  lang: "ru",
)
#set par(leading: 0.5em, spacing: 0.6em)
#show raw: set text(font: ("PT Mono", "Menlo", "Courier New"), size: 0.88em)
#set list(
  marker: text(fill: misis-blue, weight: "bold", "▪"),
  body-indent: 0.45em,
  spacing: 0.44em,
)

// Компоненты оформления
#let card(
  fill: surface,
  stroke: 0.8pt + border,
  accent: none,
  inset: 12pt,
  radius: 8pt,
  height: auto,
  body,
) = {
  if accent != none {
    block(
      width: 100%,
      height: height,
      fill: fill,
      stroke: (left: 3.5pt + accent, rest: stroke),
      radius: radius,
      inset: inset,
      breakable: false,
      body,
    )
  } else {
    block(
      width: 100%,
      height: height,
      fill: fill,
      stroke: stroke,
      radius: radius,
      inset: inset,
      breakable: false,
      body,
    )
  }
}

#let pill(bg: surface-blue, fg: misis-navy, body) = box(
  fill: bg,
  radius: 99pt,
  inset: (x: 8pt, y: 2.5pt),
  text(size: 11.5pt, weight: "bold", fill: fg, body),
)

#let swatch(col, label) = box(baseline: 15%)[
  #box(width: 9pt, height: 9pt, radius: 99pt, fill: col)
  #h(4pt)
  #text(size: 13pt, weight: "bold", fill: ink, label)
]

// ============================================================================
// СЛАЙД 1 — ТИТУЛЬНЫЙ (БЕЗ НОМЕРА)
// ============================================================================
#title-slide[
  // Левая вертикальная акцентная полоса в градиенте МИСиС
  #place(top + left, box(
    width: 7pt,
    height: 100%,
    fill: gradient.linear(misis-navy, misis-blue, misis-cyan, angle: 90deg),
  ))

  // Декоративные концентрические дуги МИСиС справа по центру-низу (не мешают тексту)
  #place(bottom + right, dx: 2.6cm, dy: 0.9cm)[
    #cetz.canvas({
      import cetz.draw: *
      arc(
        (0, 0),
        start: 110deg,
        stop: 200deg,
        radius: 5.2,
        stroke: 16pt + misis-cyan.transparentize(86%),
      )
      arc(
        (0, 0),
        start: 118deg,
        stop: 215deg,
        radius: 3.6,
        stroke: 12pt + misis-blue.transparentize(90%),
      )
      arc(
        (0, 0),
        start: 125deg,
        stop: 230deg,
        radius: 2.1,
        stroke: 9pt + misis-navy.transparentize(92%),
      )
    })
  ]

  #pad(left: 1.85cm, right: 1.55cm, top: 1.15cm, bottom: 1.15cm)[
    // Верхняя строка: официальный логотип НИТУ «МИСИС» + фирменный типографский бейдж кафедры
    #grid(
      columns: (auto, 1fr, auto),
      align: (horizon + left, horizon, horizon + right),
      image("assets/misis-logo.svg", height: 1.85cm),
      [],
      box(
        stroke: (left: 3pt + misis-blue),
        inset: (left: 11pt, y: 3pt),
        align(left)[
          #text(
            size: 14pt,
            weight: "bold",
            fill: misis-navy,
          )[Кафедра инженерной кибернетики]\
          #v(2pt)
          #text(
            size: 12pt,
            fill: misis-slate,
          )[Институт ИТКН · 01.03.04 Прикладная математика]
        ],
      ),
    )

    #v(1.25cm)

    // Бейдж типа работы
    #box(
      fill: surface-blue,
      stroke: 0.7pt + misis-blue.lighten(60%),
      radius: 99pt,
      inset: (x: 12pt, y: 4.5pt),
      text(size: 12pt, weight: "bold", fill: misis-blue, tracking: 0.06em)[
        НАУЧНО-ИССЛЕДОВАТЕЛЬСКАЯ РАБОТА · 7-Й СЕМЕСТР
      ],
    )

    #v(0.5cm)

    // Официальная тема НИР
    #block(width: 90%)[
      #text(size: 25.5pt, weight: "bold", fill: misis-navy, tracking: -0.01em)[
        #set par(leading: 0.38em)
        Алгоритм и программная реализация поиска оптимального маршрута в дорожной сети с динамически изменяющимися весами ребер
      ]
    ]

    #v(0.4cm)

    #block(width: 82%)[
      #text(size: 16pt, fill: misis-slate)[
        Точные иерархические ускорения на дорожной сети Москвы и архитектура гибридной обучаемой эвристики
      ]
    ]

    #v(1fr)

    // Нижняя строка метаданных (студент, руководитель, год)
    #line(length: 100%, stroke: 0.8pt + border)
    #v(0.4cm)
    #grid(
      columns: (1.15fr, 1.15fr, auto),
      column-gutter: 1.2cm,
      align: (bottom + left, bottom + left, bottom + right),
      [
        #text(size: 11.5pt, fill: soft)[Выполнил студент]\
        #v(2pt)
        #text(size: 16pt, weight: "bold", fill: ink)[Мичков Е.В.] #text(
          size: 15pt,
          fill: misis-slate,
        )[· группа БПМ-23-РК-1]
      ],
      [
        #text(size: 11.5pt, fill: soft)[Научный руководитель]\
        #v(2pt)
        #text(size: 16pt, weight: "bold", fill: ink)[ассистент Вишневский М.Р.]
      ],
      [
        #text(size: 15.5pt, weight: "bold", fill: misis-navy)[Москва, 2027]
      ],
    )
  ]
]

// ============================================================================
// СЛАЙД 2 — АКТУАЛЬНОСТЬ И ЦЕЛЬ
// ============================================================================
#content-slide(
  section: "01 · Введение",
  title: "Актуальность задачи и цель исследования",
)[
  // Верхний ряд: 3 ключевых измеренных факта напрямую из route_shifts.json
  #grid(
    columns: (1fr, 1fr, 1fr),
    column-gutter: 0.55cm,
    card(
      fill: surface-blue,
      stroke: 0.9pt + misis-blue.lighten(65%),
      inset: 11pt,
      height: 4.15cm,
    )[
      #text(size: 29pt, weight: "bold", fill: misis-blue)[
        #fmt-dec(route-shifts.changed_in_any_peak_share_pct, digits: 1)~%
      ]
      #v(0.08cm)
      #text(
        size: 15.5pt,
        weight: "bold",
        fill: misis-navy,
      )[маршрутов меняют путь в пик]
      #v(0.06cm)
      #text(size: 13.5pt, fill: muted)[
        #route-shifts.changed_in_any_peak_pairs из #route-shifts.total_pairs пар Москвы перестраиваются относительно ночи 03:00
      ]
    ],
    card(
      fill: surface-amber,
      stroke: 0.9pt + col-dijk.lighten(55%),
      inset: 11pt,
      height: 4.15cm,
    )[
      #text(size: 29pt, weight: "bold", fill: col-dijk)[
        #fmt-dec(route-shifts.changed_morning_vs_evening_share_pct, digits: 1)~%
      ]
      #v(0.08cm)
      #text(size: 15.5pt, weight: "bold", fill: ink)[маятниковый эффект трафика]
      #v(0.06cm)
      #text(size: 13.5pt, fill: muted)[
        #route-shifts.changed_morning_vs_evening_pairs из #route-shifts.total_pairs пар имеют разный оптимум утром (08:30) и вечером (18:30)
      ]
    ],
    card(
      fill: rgb("#fef2f2"),
      stroke: 0.9pt + col-peak.lighten(65%),
      inset: 11pt,
      height: 4.15cm,
    )[
      #text(size: 29pt, weight: "bold", fill: col-peak)[
        +#fmt-dec(shift-1830.travel_time_increase_pct_mean, digits: 1)~%
      ]
      #v(0.08cm)
      #text(
        size: 15.5pt,
        weight: "bold",
        fill: ink,
      )[рост времени в пути в 18:30]
      #v(0.06cm)
      #text(size: 13.5pt, fill: muted)[
        До +#fmt-dec(shift-1830.travel_time_increase_pct_max, digits: 1)~%; статический ночной путь проигрывает до +#fmt-dec(shift-1830.static_route_penalty_pct_p95, digits: 1)~% (p95)
      ]
    ],
  )

  #v(0.32cm)

  // Нижний ряд: цели 7-го семестра (НИР) и 8-го семестра (ВКР)
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 0.65cm,
    card(fill: white, accent: col-ch, inset: 12pt, height: 5.55cm)[
      #pill(bg: surface-green, fg: col-ch)[ЦЕЛЬ НИР · 7-Й СЕМЕСТР]
      #v(0.24cm)
      #text(size: 16pt)[
        Создать *единый нативный Rust-движок* точных алгоритмов ускорения (`TD-Dijkstra`, `TD-ALT`, `CH-Potentials`) на реальной дорожной сети Москвы с эмпирической калибровкой, 100~% верификацией маршрутов и веб-визуализатором.
      ]
    ],
    card(fill: white, accent: misis-blue, inset: 12pt, height: 5.55cm)[
      #pill(bg: surface-blue, fg: misis-blue)[ЦЕЛЬ ВКР · 8-Й СЕМЕСТР]
      #v(0.24cm)
      #text(size: 16pt)[
        Преодолеть деградацию статических оценок в часы пик: сравнить на том же движке *`CATCHUp`* и гибрид *`CH-Potentials + GNN`* с асимметричным обучением и *конформной калибровкой* ошибки маршрута.
      ]
    ],
  )

  #v(0.28cm)

  #card(fill: surface, inset: 9pt)[
    #align(center)[
      #text(size: 14.5pt, fill: ink)[
        *Проблема:* статические графы дают неоптимальные пути, а классический `TD-Dijkstra` требует 10–24 мс на запрос в мегаполисе.
      ]
    ]
  ]
]

// ============================================================================
// СЛАЙД 3 — ПОСТАНОВКА ЗАДАЧИ TDSP И СВОЙСТВО FIFO
// ============================================================================
#content-slide(
  section: "02 · Математическая постановка",
  title: "Задача самого раннего прибытия (TDSP) и свойство FIFO",
)[
  #grid(
    columns: (1.36fr, 1fr),
    column-gutter: 0.7cm,
    align: top,
    // Левая колонка: компактная строгая формализация + теорема Орды–Рома
    [
      #card(fill: surface, inset: 10.5pt)[
        #text(size: 15pt)[
          *Класс задачи:* дискретная комбинаторная оптимизация на динамическом ориентированном мультиграфе $G = (V, E)$, $|V| = n$, $|E| = m$.
        ]
        #v(0.16cm)
        #text(size: 15pt)[
          *Функция времени проезда (TTF):* $f_e : cal(T) -> cal(D)_(> 0)$, периодическая с $Pi = 86 thin 400 thin 000$ мс (константа или кусочно-линейная), со *свойством FIFO*:
        ]
        #v(0.06cm)
        #align(center)[
          #box(fill: white, stroke: 0.6pt + border-strong, radius: 6pt, inset: (
            x: 10pt,
            y: 5pt,
          ))[
            #text(size: 14.8pt, fill: misis-navy)[
              $forall sigma <= tau : quad sigma + f_e (sigma) <= tau + f_e (tau) quad <==> quad frac(y_(j+1) - y_j, t_(j+1) - t_j) >= -1$
            ]
          ]
        ]
        #v(0.16cm)
        #text(size: 15pt)[
          *Критерий Earliest Arrival* при отправлении $tau_0 in cal(T)$ вдоль $p = (e_1, dots, e_r)$:
        ]
        #v(0.06cm)
        #align(center)[
          #box(fill: white, stroke: 0.6pt + border-strong, radius: 6pt, inset: (
            x: 10pt,
            y: 5pt,
          ))[
            #text(size: 14.8pt, fill: misis-navy)[
              $a_i = a_(i-1) + f_(e_i)(a_(i-1)), quad op("EA")(s, t, tau_0) = min_(p in cal(P)(s, t)) a_r$
            ]
          ]
        ]
      ]

      #v(0.26cm)

      #card(fill: surface-blue, accent: misis-blue, inset: 10.5pt)[
        #text(size: 14.5pt)[
          *Теорема Орды–Рома (1990) и Дин (2004):* при FIFO ожидание в вершине не ускоряет прибытие — сохраняется принцип оптимальности подпутей, и `TD-Dijkstra` / согласованный `TD-A*` закрывают каждую вершину не более одного раза.
        ]
      ]
    ],
    // Правая колонка: векторная схема кусочно-линейной FIFO TTF + ADR 0001
    [
      #card(fill: white, stroke: 0.8pt + border-strong, inset: 10pt)[
        #text(
          size: 13.5pt,
          weight: "bold",
          fill: misis-navy,
        )[Суточный профиль $f_e (tau)$ и нижняя граница $underline(w)(e)$]
        #v(0.1cm)
        #align(center)[
          #cetz.canvas(length: 0.94cm, {
            import cetz.draw: *
            // Оси
            line((0, 0), (8.4, 0), stroke: 1pt + ink, mark: (
              end: ">",
              fill: ink,
            ))
            line((0, 0), (0, 3.65), stroke: 1pt + ink, mark: (
              end: ">",
              fill: ink,
            ))
            content(
              (8.55, -0.02),
              text(size: 10.5pt, fill: muted)[$tau$],
              anchor: "west",
            )
            content(
              (-0.22, 3.6),
              text(size: 10.5pt, fill: muted)[$f_e$],
              anchor: "east",
            )

            // Нижняя граница w_min
            line((0, 1.05), (7.6, 1.05), stroke: (
              paint: col-ch,
              thickness: 1.2pt,
              dash: "dashed",
            ))
            content(
              (7.78, 1.25),
              text(size: 10pt, weight: "bold", fill: col-ch)[$underline(w)(e)$],
              anchor: "west",
            )

            // Полигон заторного зазора
            let pts = (
              (0.0, 1.08),
              (1.1, 1.05),
              (2.0, 1.35),
              (2.75, 2.55),
              (3.6, 2.05),
              (4.7, 2.12),
              (5.85, 3.05),
              (6.8, 1.75),
              (7.6, 1.08),
            )
            let poly-pts = pts + ((7.6, 1.05), (0.0, 1.05))
            line(
              ..poly-pts,
              close: true,
              stroke: none,
              fill: col-peak.transparentize(86%),
            )

            // Кривая TTF
            line(..pts, stroke: 2pt + misis-blue)
            for p in pts {
              circle(p, radius: 0.08, fill: white, stroke: 1.5pt + misis-blue)
            }

            // Аннотации пиков и наклона FIFO
            content((2.75, 2.95), text(
              size: 9.5pt,
              weight: "bold",
              fill: col-peak,
            )[08:30])
            content((5.85, 3.4), text(
              size: 9.5pt,
              weight: "bold",
              fill: col-peak,
            )[18:30])
            content(
              (6.72, 2.55),
              text(size: 9.5pt, fill: misis-navy)[наклон $>= -1$],
              anchor: "west",
            )

            // Подписи времени
            for (x, lbl) in (
              (0.0, "00:00"),
              (2.75, "08:30"),
              (4.7, "14:00"),
              (5.85, "18:30"),
              (7.6, "24:00"),
            ) {
              line((x, 0), (x, -0.1), stroke: 0.7pt + soft)
              content((x, -0.35), text(size: 9pt, fill: soft, lbl))
            }
          })
        ]
      ]

      #v(0.28cm)

      #card(fill: surface, accent: misis-navy, inset: 10.5pt)[
        #text(
          size: 14.5pt,
          weight: "bold",
          fill: misis-navy,
        )[Численные гарантии (ADR 0001)]
        #v(0.1cm)
        #set text(size: 14pt)
        - Раздельные `Timestamp` и `Duration` над `f64` мс: монотонный рост через полночь; ошибка $< 2 dot 10^(-7)$ мс (против 12 мс у целых мс).
        - Направленное `fifoize_down` / `fifoize_up` сохраняет допустимость границ; на диске — целые мс.
      ]
    ],
  )
]

// ============================================================================
// СЛАЙД 4 — АНАЛИТИЧЕСКИЙ ОБЗОР ПО ОСЯМ И НАУЧНЫЙ РАЗРЫВ
// ============================================================================
#content-slide(
  section: "03 · Аналитический обзор",
  title: "Сравнение методов ускорения TDSP и научный разрыв",
)[
  #set text(size: 14pt)
  #table(
    columns: (1.45fr, 1.15fr, 1.05fr, 1.25fr, 1.1fr),
    inset: (x: 9pt, y: 8.5pt),
    stroke: (x, y) => (
      bottom: if y == 0 { 1.4pt + misis-navy } else { 0.6pt + border },
      top: if y == 0 { 1.2pt + misis-navy } else { none },
    ),
    fill: (_, y) => if y == 0 { misis-navy } else if y == 3 {
      surface-green
    } else if calc.odd(y) { white } else { surface },
    align: left + horizon,
    table.header(
      text(fill: white, weight: "bold")[Класс / метод],
      text(fill: white, weight: "bold")[Индекс и память],
      text(fill: white, weight: "bold")[Запрос],
      text(fill: white, weight: "bold")[В час пик],
      text(fill: white, weight: "bold")[Точность],
    ),
    [*`TD-Dijkstra`*\ #text(size: 11.5pt, fill: soft)[Орда–Ром, 1990]],
    [Нет · $O(1)$],
    [Десятки мс (база)],
    [Стабилен, но медленный],
    [#text(fill: col-ch, weight: "bold")[Точный (0~%)]],

    [*`TD-ALT`*\ #text(size: 11.5pt, fill: soft)[Goldberg, 2005; Delling, 2009]],
    [< 1 с · 22–43 МиБ],
    [Умеренный (2–8×)],
    [Слабеет на нижних весах],
    [#text(fill: col-ch, weight: "bold")[Точный (0~%)]],

    [*`CH-Potentials`*\ #text(size: 11.5pt, fill: soft)[Strasser, Zeitz, 2022]],
    [*< 1 с · 10,5 МиБ*],
    [*Быстрый (6–91×)*],
    [Просадка от пробок],
    [#text(fill: col-ch, weight: "bold")[Точный (0~%)]],

    [*`TCH` / `CATCHUp`*\ #text(size: 11.5pt, fill: soft)[Batz, 2013; Strasser, 2021]],
    [Минуты ·\ сотни МиБ–ГБ],
    [Субмиллисекунды],
    [Стабилен; кастомизация],
    [Точный / $epsilon_("approx")$],

    [*`GNN`-эвристики*\ #text(size: 11.5pt, fill: soft)[Neural A\*, 2021; PHIL, 2022]],
    [Офлайн GPU-обучение],
    [Оверхед инференса],
    [Учитывает профиль пика],
    [#text(fill: col-peak, weight: "bold")[Нет гарантии]],
  )

  #v(0.5cm)

  #card(fill: surface-blue, accent: misis-blue, inset: 14pt)[
    #grid(
      columns: (auto, 1fr),
      column-gutter: 0.55cm,
      align: horizon,
      pill(bg: misis-blue, fg: white)[НАУЧНЫЙ РАЗРЫВ],
      text(size: 15.5pt, fill: ink)[
        1. Иерархические (`CH-Potentials`, `CATCHUp`) и обучаемые (`GNN`) ускорения почти не сравниваются *на одном нативном движке* и реальной сети российского мегаполиса.\
        2. Существующие `GNN`-эвристики не дают *математической гарантии ошибки* — для её закрытия в ВКР вводится *конформная калибровка* поверх `CH-Potentials`.
      ],
    )
  ]
]

// ============================================================================
// СЛАЙД 5 — КОНЦЕПТ И АРХИТЕКТУРА ПРОГРАММНОЙ СИСТЕМЫ (CeTZ)
// ============================================================================
#content-slide(
  section: "04 · Архитектура системы",
  title: "Концепт программного комплекса (7-й и 8-й семестры)",
)[
  #align(center)[
    #cetz.canvas(length: 1cm, {
      import cetz.draw: *

      // Контейнер 7-го семестра
      rect(
        (0, 4.55),
        (26.2, 9.75),
        radius: 0.28,
        fill: surface,
        stroke: 1.1pt + misis-navy.lighten(30%),
      )
      content(
        (0.45, 9.42),
        text(
          size: 11.5pt,
          weight: "bold",
          fill: misis-navy,
        )[7-Й СЕМЕСТР · РЕАЛИЗОВАНО (RUST 1.100.1)],
        anchor: "west",
      )

      // Контейнер 8-го семестра
      rect((0, 0.2), (26.2, 4.05), radius: 0.28, fill: rgb("#f5f3ff"), stroke: (
        paint: col-ml.lighten(20%),
        thickness: 1.1pt,
        dash: "dashed",
      ))
      content(
        (0.45, 3.72),
        text(
          size: 11.5pt,
          weight: "bold",
          fill: col-ml,
        )[8-Й СЕМЕСТР · РАСШИРЕНИЕ ВКР],
        anchor: "west",
      )

      // Хелпер блока модуля
      let mod-box(
        x1,
        y1,
        x2,
        y2,
        title-txt,
        sub-txt,
        border-col,
        bg: white,
        title-col: misis-navy,
      ) = {
        rect(
          (x1, y1),
          (x2, y2),
          radius: 0.22,
          fill: bg,
          stroke: 1.3pt + border-col,
        )
        let cx = (x1 + x2) / 2
        let cy = (y1 + y2) / 2
        content(
          (cx, cy + 0.52),
          text(size: 12.5pt, weight: "bold", fill: title-col, title-txt),
          anchor: "center",
        )
        content(
          (cx, cy - 0.36),
          align(center, text(size: 10.5pt, fill: muted, sub-txt)),
          anchor: "center",
        )
      }

      // Модули 7-го семестра
      mod-box(
        0.5,
        5.2,
        5.7,
        8.78,
        "network-import",
        [OSM `.osm.pbf` Москвы\ + Яндекс GPS (`arXiv`)\ → `NetworkSnapshot`],
        misis-blue,
      )
      mod-box(
        6.7,
        5.2,
        11.9,
        8.78,
        "road-graph",
        [CSR прямой/обратный\ `Ttf` (FIFO `f64` мс)\ `EpochTable` $O(1)$],
        misis-navy,
      )
      mod-box(
        12.9,
        5.2,
        18.8,
        8.78,
        "routing",
        [Единый `TdRouter`\ `TD-Dijkstra` · `TD-ALT`\ `CH-Potentials` · `verify`],
        col-ch,
      )
      mod-box(
        19.9,
        7.18,
        25.7,
        9.05,
        "harness",
        [Ранги $2^(10)..2^(17)$, 4 среза\ → `results/moscow-v1/`],
        misis-navy,
        bg: surface-blue,
      )
      mod-box(
        19.9,
        4.85,
        25.7,
        6.78,
        "server + web/",
        [`axum` + `MapLibre GL`\ `SearchSpace`, Ночь/Пик],
        col-dijk,
        bg: surface-amber,
      )

      // Стрелки 7-го семестра
      let arr = (end: ">", fill: misis-navy, scale: 0.9)
      line((5.7, 7.0), (6.7, 7.0), stroke: 1.5pt + misis-navy, mark: arr)
      line((11.9, 7.0), (12.9, 7.0), stroke: 1.5pt + misis-navy, mark: arr)
      line((18.8, 7.82), (19.9, 8.12), stroke: 1.5pt + misis-navy, mark: arr)
      line((18.8, 6.12), (19.9, 5.82), stroke: 1.5pt + col-dijk, mark: (
        end: ">",
        fill: col-dijk,
        scale: 0.9,
      ))

      // Модули 8-го семестра
      mod-box(
        0.5,
        0.65,
        6.9,
        3.15,
        "CCH / TCH / CATCHUp",
        [Кастомизация шорткатов\ упрощение TTF ($epsilon_("approx")$)],
        col-ml,
        title-col: col-ml,
      )
      mod-box(
        7.8,
        0.65,
        13.6,
        3.15,
        "Offline GNN (PyTorch)",
        [`GraphSAGE` / `GAT`\ эмбеддинги вершин $Z$],
        col-ml,
        title-col: col-ml,
      )
      mod-box(
        14.5,
        0.65,
        20.5,
        3.15,
        "Rust-скорер + Конформ",
        [Наносек. $phi_theta$ + `CH-Pot`\ pinball loss + квантиль $hat(q)_(1-alpha)$],
        col-ml,
        title-col: col-ml,
      )
      mod-box(
        21.4,
        0.65,
        25.7,
        3.15,
        "Pareto-фронт",
        [Время · память\ гарантия ошибки],
        misis-blue,
        bg: surface-blue,
        title-col: misis-blue,
      )

      // Стрелки 8-го семестра
      let arr-ml = (end: ">", fill: col-ml, scale: 0.9)
      line((13.6, 1.9), (14.5, 1.9), stroke: 1.4pt + col-ml, mark: arr-ml)
      line((20.5, 1.9), (21.4, 1.9), stroke: 1.4pt + col-ml, mark: arr-ml)
      // Связи снизу вверх к ядру routing без пересечения заголовка
      line(
        (6.9, 2.75),
        (7.35, 2.75),
        (7.35, 4.3),
        (14.7, 4.3),
        (14.7, 5.2),
        stroke: (paint: col-ml, thickness: 1.2pt, dash: "dashed"),
        mark: arr-ml,
      )
      line(
        (17.5, 3.15),
        (17.5, 5.2),
        stroke: (paint: col-ml, thickness: 1.2pt, dash: "dashed"),
        mark: arr-ml,
      )
      line(
        (25.7, 8.12),
        (25.98, 8.12),
        (25.98, 1.9),
        (25.7, 1.9),
        stroke: (paint: misis-blue, thickness: 1.2pt, dash: "dashed"),
        mark: (end: ">", fill: misis-blue, scale: 0.85),
      )
    })
  ]

  #v(0.25cm)

  // Нижняя строка выбора ИТ-стека
  #card(fill: surface, inset: 9pt)[
    #align(center)[
      #text(size: 13.5pt, fill: ink)[
        *ИТ-стек:* #text(weight: "bold", fill: misis-navy)[Rust 1.100.1] (без GC, единый горячий путь) · #text(weight: "bold", fill: misis-navy)[axum + MapLibre GL] (визуализатор без API-ключей) · #text(weight: "bold", fill: col-ml)[PyTorch / PyG] (офлайн GNN) · #text(weight: "bold", fill: misis-navy)[Typst] (данные из `results/`)
      ]
    ]
  ]
]

// ============================================================================
// СЛАЙД 6 — ДАННЫЕ МОСКВЫ И МЕТОДИКА ОЦЕНКИ РЕЗУЛЬТАТОВ
// ============================================================================
#content-slide(
  section: "05 · Данные и методика",
  title: "Дорожная сеть Москвы и протокол оценки результатов",
)[
  #grid(
    columns: (1.05fr, 1fr),
    column-gutter: 0.65cm,
    align: top,
    // Левая колонка: граф Москвы и эмпирическая калибровка
    [
      #text(
        size: 15.5pt,
        weight: "bold",
        fill: misis-navy,
      )[Снимок дорожной сети (`moscow.snapshot`)]
      #v(0.2cm)
      #grid(
        columns: (1fr, 1fr, 1fr),
        column-gutter: 0.28cm,
        card(fill: surface-blue, inset: 8.5pt, height: 2.35cm)[
          #text(size: 19pt, weight: "bold", fill: misis-navy)[#fmt-int(
            manifest.node_count,
          )]\
          #text(size: 11.5pt, fill: muted)[перекрёстков (SCC)]
        ],
        card(fill: surface-blue, inset: 8.5pt, height: 2.35cm)[
          #text(size: 19pt, weight: "bold", fill: misis-navy)[#fmt-int(
            manifest.arc_count,
          )]\
          #text(size: 11.5pt, fill: muted)[направленных дуг]
        ],
        card(fill: surface-amber, inset: 8.5pt, height: 2.35cm)[
          #text(
            size: 19pt,
            weight: "bold",
            fill: col-dijk,
          )[#fmt-dec(manifest.dynamic_arc_share_pct, digits: 1)~%]\
          #text(
            size: 11.5pt,
            fill: muted,
          )[динамич. (#fmt-int(manifest.dynamic_arc_count))]
        ],
      )

      #v(0.26cm)

      #card(fill: surface, inset: 10.5pt)[
        #set text(size: 14.5pt)
        #set list(spacing: 0.35em)
        - *Топология OSM (`BBBike Moscow`):* наибольшая SCC, сжатие 2-валентных узлов в *3,59×* (639~тыс. → 178~тыс.); 1,64~млн точек кривизны вынесены в слой `ArcGeometry`.
        - *Эмпирическая калибровка (`arXiv:2510.02278`):* по 960 сегментам (*21,04~млн* будних GPS-наблюдений Яндекс Карт, HTTP Range без скачивания 29,2~ГБ) извлечены 8 суточных кривых.
        - *Пространственная модуляция:* радиальное затухание от центра + маятниковый пик (08:30 к центру, 18:30 из центра) + строгое `fifoize`.
      ]
    ],
    // Правая колонка: методика экспериментов harness
    [
      #text(
        size: 15.5pt,
        weight: "bold",
        fill: misis-navy,
      )[Методика оценки (`crates/harness`)]
      #v(0.2cm)
      #card(fill: white, accent: misis-blue, inset: 10.5pt)[
        #set text(size: 14.5pt)
        #set list(spacing: 0.35em)
        - *Ранги Дейкстры:* $2^(10), 2^(12), 2^(14), 2^(16), 2^(17)$ — по *#manifest.rank_queries_per_rank запросов* на ранг на срезах 03:00 и 18:30.
        - *Влияние времени суток:* парный дизайн — одни и те же *#manifest.tod_queries_per_slice пар* $(s, t)$ в 03:00, 08:30, 14:00 и 18:30.
        - *Двойные метрики:* время p50 / p95 / p99 (`bench-final`, #manifest.cpu_model) + машинно-независимые `settled`, `relaxed`, `ttf_evals`.
      ]

      #v(0.26cm)

      #card(fill: surface-green, accent: col-ch, inset: 10.5pt)[
        #set text(size: 14.5pt)
        #set list(spacing: 0.32em)
        *Воспроизводимость и 100~% контроль:*
        - каждый маршрут проходит сертификат `verify_route` и сверку с `TD-Dijkstra` (допуск $10^(-6)$ мс);
        - запуск на грязном git-дереве запрещён; манифест хранит `git_sha`, `seed` = #manifest.seed, SHA-256 и CRC32 снимка.
      ]
    ],
  )
]

// ============================================================================
// СЛАЙД 7 — РЕАЛИЗОВАННЫЕ АЛГОРИТМЫ УСКОРЕНИЯ
// ============================================================================
#content-slide(
  section: "06 · Алгоритмы 7-го семестра",
  title: "Реализованные точные алгоритмы: TD-ALT и CH-Potentials",
)[
  #grid(
    columns: (1fr, 1fr),
    column-gutter: 0.65cm,
    align: top,
    // Карточка TD-ALT
    card(
      fill: white,
      stroke: 0.9pt + col-alt.lighten(55%),
      accent: col-alt,
      inset: 11.5pt,
      height: 10.7cm,
    )[
      #grid(
        columns: (1fr, auto),
        align: (horizon + left, horizon + right),
        text(
          size: 17.5pt,
          weight: "bold",
          fill: col-alt,
        )[`TD-ALT` (A\* с ориентирами)],
        pill(bg: surface-blue, fg: col-alt)[0~% ошибки],
      )
      #v(0.2cm)
      #box(fill: surface, radius: 6pt, inset: (x: 8pt, y: 6pt), width: 100%)[
        #align(center)[
          #text(size: 13pt, fill: misis-navy)[
            $h_t^("ALT")(v) = max_(l in L) max{0, d_(underline(w))(l, t) - d_(underline(w))(l, v),\ d_(underline(w))(v, l) - d_(underline(w))(t, l)}$
          ]
        ]
      ]
      #v(0.22cm)
      #set text(size: 14.8pt)
      #set list(spacing: 0.36em)
      - *Предобработка:* $K in {8, 16}$ ориентиров (`Farthest` / `Random`), прямые и обратные расстояния по $underline(w)(e)$ в `node-major` раскладке (1–2 кэш-линии).
      - *Строгое отсечение тупиков (`Option<Duration>`):* при недостижимости `target` через ориентир $l$ возвращается `None` ($+infinity$) — сохраняется согласованность на любых орграфах.
      - *Tie-breaking по большему $g$:* прорезает плато равных $f$-оценок прямо к цели.
    ],
    // Карточка CH-Potentials
    card(
      fill: white,
      stroke: 0.9pt + col-ch.lighten(55%),
      accent: col-ch,
      inset: 11.5pt,
      height: 10.7cm,
    )[
      #grid(
        columns: (1fr, auto),
        align: (horizon + left, horizon + right),
        text(
          size: 17.5pt,
          weight: "bold",
          fill: col-ch,
        )[`CH-Potentials` (иерархия сжатий)],
        pill(bg: surface-green, fg: col-ch)[0~% ошибки],
      )
      #v(0.2cm)
      #box(fill: surface, radius: 6pt, inset: (x: 8pt, y: 6pt), width: 100%)[
        #align(center)[
          #text(size: 13pt, fill: misis-navy)[
            $h_t^("CH")(x) = min{ B[x],\ min_((x, y) in G^(arrow.t)) (underline(w)(x, y) + h_t^("CH")(y)) } = d_(underline(w))(x, t)$
          ]
        ]
      ]
      #v(0.22cm)
      #set text(size: 14.8pt)
      #set list(spacing: 0.36em)
      - *Иерархия по $underline(w)(e)$:* #fmt-int(int(prep-ch.shortcuts)) шорткатов за #fmt-dec(prep-ch.median_ms, digits: 0) мс; свидетельский поиск ограничен (40 вершин, 5 хопов) — лишь лишние шорткаты без потери точности.
      - *Ленивый расчёт:* обратный обход $B[x]$ от $t$ по $G^(arrow.b)$ + итеративный post-order по DAG $G^(arrow.t)$ с мемоизацией.
      - *Теоретический предел для $underline(w)$:* $h_t^("CH")(x) = d_(underline(w))(x, t) >= h_t^("ALT")(x)$ — пространство поиска вложено в `TD-ALT`.
    ],
  )

  #v(0.32cm)

  // Общая инженерная база горячего пути
  #card(fill: surface, inset: 9pt)[
    #align(center)[
      #text(size: 14pt, fill: ink)[
        *Единый горячий путь:* сброс меток `EpochTable` за $O(1)$ · трассировка `SearchSpaceSink` нулевой стоимости (`NoopSink` ZST) · бинарный кэш с SHA-256
      ]
    ]
  ]
]

// ============================================================================
// ХЕЛПЕР ГРАФИКА ДЛЯ СЛАЙДА 8 (лог. шкала p50 по рангам Дейкстры)
// ============================================================================
#let rank-chart(slice-key, chart-title, callouts) = {
  let exps = (10, 12, 14, 16, 17)
  let x-pos = (0.0, 2.35, 4.7, 7.05, 9.4)
  // Логарифмическая ось Y: от 0.025 до 25 мс (3 порядка)
  let log-min = calc.log(0.025, base: 10)
  let log-max = calc.log(25.0, base: 10)
  let y-h = 6.2
  let map-y(ms) = (
    (calc.log(float(ms), base: 10) - log-min) / (log-max - log-min) * y-h
  )

  let series-spec = (
    ("td_dijkstra", col-dijk, "solid", 2.2pt, "circle"),
    ("td_alt_f16", col-alt, "solid", 1.9pt, "square"),
    ("td_alt_f8", col-alt8, "dashed", 1.7pt, "diamond"),
    ("td_ch_potentials", col-ch, "solid", 2.4pt, "triangle"),
  )

  card(fill: white, stroke: 0.8pt + border-strong, inset: 10pt)[
    #text(size: 14.5pt, weight: "bold", fill: misis-navy, chart-title)
    #v(0.12cm)
    #align(center)[
      #cetz.canvas(length: 0.97cm, {
        import cetz.draw: *

        // Горизонтальная сетка и тики Y
        for (yv, lbl) in (
          (0.03, "0,03"),
          (0.1, "0,1"),
          (0.3, "0,3"),
          (1.0, "1"),
          (3.0, "3"),
          (10.0, "10"),
          (20.0, "20"),
        ) {
          let yy = map-y(yv)
          line((0, yy), (9.8, yy), stroke: 0.5pt + border)
          content(
            (-0.18, yy),
            text(size: 9.5pt, fill: soft, lbl),
            anchor: "east",
          )
        }

        // Оси
        line((0, 0), (9.9, 0), stroke: 0.9pt + ink)
        line((0, 0), (0, y-h + 0.15), stroke: 0.9pt + ink)
        content(
          (-0.95, y-h / 2),
          std.rotate(-90deg, text(
            size: 10pt,
            fill: muted,
          )[Медиана p50, мс (лог.)]),
          anchor: "center",
        )

        // Тики X
        for (i, exp) in exps.enumerate() {
          let xx = x-pos.at(i)
          line((xx, 0), (xx, -0.12), stroke: 0.7pt + ink)
          content(
            (xx, -0.42),
            text(size: 10.5pt, fill: ink)[$2^#exp$],
            anchor: "center",
          )
        }
        content(
          (4.7, -0.92),
          text(size: 10pt, fill: muted)[Ранг Дейкстры (число раскрытых вершин)],
          anchor: "center",
        )

        // Кривые алгоритмов напрямую из ranks.csv
        for (algo, col, dash-mode, th, shape) in series-spec {
          let pts = ()
          for (i, exp) in exps.enumerate() {
            let row = find-rank(slice-key, exp, algo)
            pts.push((x-pos.at(i), map-y(row.p50_ms)))
          }
          let st = if dash-mode == "dashed" {
            (paint: col, thickness: th, dash: "dashed")
          } else {
            (paint: col, thickness: th)
          }
          line(..pts, stroke: st)
          for p in pts {
            if shape == "circle" {
              circle(p, radius: 0.1, fill: col, stroke: 0.8pt + white)
            } else if shape == "square" {
              rect(
                (p.at(0) - 0.085, p.at(1) - 0.085),
                (p.at(0) + 0.085, p.at(1) + 0.085),
                fill: col,
                stroke: 0.8pt + white,
              )
            } else if shape == "diamond" {
              line(
                (p.at(0), p.at(1) + 0.11),
                (p.at(0) + 0.11, p.at(1)),
                (p.at(0), p.at(1) - 0.11),
                (p.at(0) - 0.11, p.at(1)),
                close: true,
                fill: white,
                stroke: 1.3pt + col,
              )
            } else {
              line(
                (p.at(0), p.at(1) + 0.12),
                (p.at(0) + 0.11, p.at(1) - 0.09),
                (p.at(0) - 0.11, p.at(1) - 0.09),
                close: true,
                fill: col,
                stroke: 0.7pt + white,
              )
            }
          }
        }

        // Индивидуальные выноски ускорений
        callouts(map-y, x-pos)
      })
    ]
  ]
}

// ============================================================================
// СЛАЙД 8 — РЕЗУЛЬТАТЫ ПО РАНГАМ ДЕЙКСТРЫ (2^10..2^17)
// ============================================================================
#let r-03-d17 = find-rank("03:00", 17, "td_dijkstra")
#let r-03-ch17 = find-rank("03:00", 17, "td_ch_potentials")
#let r-18-ch14 = find-rank("18:30", 14, "td_ch_potentials")
#let r-18-ch17 = find-rank("18:30", 17, "td_ch_potentials")
#let r-18-d17 = find-rank("18:30", 17, "td_dijkstra")

#content-slide(
  section: "07 · Экспериментальные результаты",
  title: "Масштабирование по рангам Дейкстры (2¹⁰ … 2¹⁷)",
)[
  // Единая горизонтальная легенда
  #align(center)[
    #box(fill: surface, stroke: 0.7pt + border, radius: 99pt, inset: (
      x: 14pt,
      y: 4.5pt,
    ))[
      #swatch(col-dijk)[TD-Dijkstra]
      #h(16pt)
      #swatch(col-alt)[TD-ALT (F16)]
      #h(16pt)
      #swatch(col-alt8)[TD-ALT (F8, пунктир)]
      #h(16pt)
      #swatch(col-ch)[TD-CH-Potentials]
    ]
  ]

  #v(0.24cm)

  #grid(
    columns: (1fr, 1fr),
    column-gutter: 0.55cm,
    // Левый график: 03:00
    rank-chart(
      "03:00",
      "Ночь 03:00 (свободное движение)",
      (map-y, x-pos) => {
        import cetz.draw: *
        let x17 = x-pos.at(4)
        let y-d = map-y(r-03-d17.p50_ms)
        let y-c = map-y(r-03-ch17.p50_ms)
        // Вертикальная стрелка ускорения на 2^17
        line(
          (x17 + 0.3, y-d - 0.12),
          (x17 + 0.3, y-c + 0.12),
          stroke: 1.5pt + col-ch,
          mark: (start: ">", end: ">", fill: col-ch, scale: 0.75),
        )
        // Выноска в чистой белой зоне между ALT и CH-Potentials
        content(
          (x17 - 0.12, 2.38),
          box(
            fill: surface-green,
            stroke: 0.85pt + col-ch,
            radius: 5pt,
            inset: (x: 6.5pt, y: 4pt),
          )[
            #align(center)[
              #text(
                size: 11.5pt,
                weight: "bold",
                fill: col-ch,
              )[#fmt-x(r-03-ch17.speedup_time_p50, digits: 1) время]\
              #text(
                size: 10pt,
                fill: ink,
              )[#fmt-x(r-03-ch17.speedup_settled_p50, digits: 1) раскр.]
            ]
          ],
          anchor: "east",
        )
        // Подписи крайних значений
        content(
          (x17 - 0.18, y-d + 0.28),
          text(
            size: 9.5pt,
            weight: "bold",
            fill: col-dijk,
          )[#fmt-dec(r-03-d17.p50_ms, digits: 1) мс],
          anchor: "east",
        )
        content(
          (x17 - 0.15, y-c - 0.36),
          text(
            size: 9.5pt,
            weight: "bold",
            fill: col-ch,
          )[#fmt-dec(r-03-ch17.p50_ms, digits: 2) мс],
          anchor: "east",
        )
      },
    ),
    // Правый график: 18:30
    rank-chart(
      "18:30",
      "Вечерний пик 18:30 (максимальные пробки)",
      (map-y, x-pos) => {
        import cetz.draw: *
        let x14 = x-pos.at(2)
        let x17 = x-pos.at(4)
        let y-c14 = map-y(r-18-ch14.p50_ms)
        let y-d17 = map-y(r-18-d17.p50_ms)
        let y-c17 = map-y(r-18-ch17.p50_ms)
        // Пик ускорения на 2^14 — чисто ниже зелёной кривой
        content(
          (x14 + 0.35, y-c14 - 0.85),
          box(
            fill: surface-green,
            stroke: 0.75pt + col-ch,
            radius: 4pt,
            inset: (x: 5.5pt, y: 3pt),
          )[
            #text(
              size: 10.5pt,
              weight: "bold",
              fill: col-ch,
            )[#fmt-x(r-18-ch14.speedup_time_p50, digits: 1) на $2^(14)$]
          ],
          anchor: "north",
        )
        // Ускорение на 2^17 — чисто ниже зелёной кривой
        line(
          (x17 + 0.3, y-d17 - 0.12),
          (x17 + 0.3, y-c17 + 0.12),
          stroke: 1.4pt + col-ch,
          mark: (start: ">", end: ">", fill: col-ch, scale: 0.7),
        )
        content(
          (x17 + 0.25, y-c17 - 1.2),
          box(
            fill: surface-green,
            stroke: 0.85pt + col-ch,
            radius: 5pt,
            inset: (x: 6pt, y: 3.5pt),
          )[
            #text(
              size: 11pt,
              weight: "bold",
              fill: col-ch,
            )[#fmt-x(r-18-ch17.speedup_time_p50, digits: 1) на $2^(17)$]
          ],
          anchor: "north-east",
        )
        content(
          (x17 - 0.18, y-d17 + 0.28),
          text(
            size: 9.5pt,
            weight: "bold",
            fill: col-dijk,
          )[#fmt-dec(r-18-d17.p50_ms, digits: 1) мс],
          anchor: "east",
        )
        content(
          (x17 + 0.25, y-c17 - 0.5),
          text(
            size: 9.5pt,
            weight: "bold",
            fill: col-ch,
          )[#fmt-dec(r-18-ch17.p50_ms, digits: 2) мс],
          anchor: "north-east",
        )
      },
    ),
  )

  #v(0.24cm)

  #card(fill: surface, inset: 9pt)[
    #align(center)[
      #text(size: 14.5pt)[
        *Вывод:* ночью выигрыш `CH-Potentials` монотонно растёт с дальностью до *#fmt-x(r-03-ch17.speedup_time_p50, digits: 1)* (*#fmt-x(r-03-ch17.speedup_settled_p50, digits: 1)* по раскрытиям); в вечерний пик 18:30 остаётся лидером (*#fmt-x(r-18-ch17.speedup_time_p50, digits: 1)–#fmt-x(r-18-ch14.speedup_time_p50, digits: 1)*), но разрыв с `TD-Dijkstra` сжимается.
      ]
    ]
  ]
]

// ============================================================================
// СЛАЙД 9 — ВЛИЯНИЕ ВРЕМЕНИ СУТОК (КЛЮЧЕВОЙ НАУЧНЫЙ ВЫВОД)
// ============================================================================
#let t03-ch = find-tod("03:00", "td_ch_potentials")
#let t08-ch = find-tod("08:30", "td_ch_potentials")
#let t14-ch = find-tod("14:00", "td_ch_potentials")
#let t18-ch = find-tod("18:30", "td_ch_potentials")
#let t18-f8 = find-tod("18:30", "td_alt_f8")
#let t18-f16 = find-tod("18:30", "td_alt_f16")

#content-slide(
  section: "08 · Влияние времени суток",
  title: "Зависимость скорости от пробок: мотивация 8-го семестра",
)[
  #grid(
    columns: (1.55fr, 1fr),
    column-gutter: 0.6cm,
    align: top,
    // Левая панель: сгруппированная столбчатая диаграмма напрямую из time_of_day.csv
    card(fill: white, stroke: 0.8pt + border-strong, inset: 11pt)[
      #grid(
        columns: (1fr, auto),
        align: (horizon + left, horizon + right),
        text(
          size: 14.5pt,
          weight: "bold",
          fill: misis-navy,
        )[Медиана времени запроса p50 (мс), 500 парных маршрутов],
        text(size: 11pt, fill: soft)[`time_of_day.csv`],
      )
      #v(0.15cm)
      #align(center)[
        #box(fill: surface, radius: 99pt, inset: (x: 10pt, y: 3pt))[
          #swatch(col-dijk)[Dijkstra]
          #h(10pt)
          #swatch(col-alt)[ALT-F16]
          #h(10pt)
          #swatch(col-alt8)[ALT-F8]
          #h(10pt)
          #swatch(col-ch)[CH-Potentials]
        ]
      ]
      #v(0.15cm)
      #align(center)[
        #cetz.canvas(length: 0.96cm, {
          import cetz.draw: *
          let y-max = 13.5
          let y-h = 7.3
          let sy(v) = float(v) / y-max * y-h

          // Горизонтальная сетка
          for yv in (0, 3, 6, 9, 12) {
            let yy = sy(yv)
            line((0, yy), (14.6, yy), stroke: 0.5pt + border)
            content(
              (-0.2, yy),
              text(size: 10pt, fill: soft)[#yv],
              anchor: "east",
            )
          }
          line((0, 0), (14.7, 0), stroke: 0.9pt + ink)
          line((0, 0), (0, y-h + 0.15), stroke: 0.9pt + ink)
          content(
            (-0.9, y-h / 2),
            std.rotate(-90deg, text(
              size: 10.5pt,
              fill: muted,
            )[Медиана p50, мс]),
            anchor: "center",
          )

          let slices = (
            ("03:00", "03:00\nночь"),
            ("08:30", "08:30\nутро"),
            ("14:00", "14:00\nдень"),
            ("18:30", "18:30\nвечер"),
          )
          let algos = (
            ("td_dijkstra", col-dijk),
            ("td_alt_f16", col-alt),
            ("td_alt_f8", col-alt8),
            ("td_ch_potentials", col-ch),
          )
          let bar-w = 0.66
          let gap = 0.10
          let group-step = 3.60

          for (gi, (sk, slbl)) in slices.enumerate() {
            let gx = 0.42 + gi * group-step
            for (ai, (ak, acol)) in algos.enumerate() {
              let row = find-tod(sk, ak)
              let val = float(row.p50_ms)
              let x0 = gx + ai * (bar-w + gap)
              let h = sy(val)
              rect((x0, 0), (x0 + bar-w, h), fill: acol, stroke: none, radius: (
                north: 0.08,
              ))
              let lbl = if val < 1.0 { fmt-dec(val, digits: 2) } else {
                fmt-dec(val, digits: 1)
              }
              content(
                (x0 + bar-w / 2, h + 0.14),
                text(size: 8.5pt, weight: "bold", fill: acol)[#lbl],
                anchor: "south",
              )

              // Бейдж ускорения высоко над CH-Potentials без касания соседнего столбца
              if ak == "td_ch_potentials" {
                let sp = float(row.speedup_time_p50)
                let sp-str = if sp < 10 { fmt-x(sp, digits: 2) } else {
                  fmt-x(sp, digits: 1)
                }
                let badge-y = calc.max(h + 2.1, 3.05)
                line(
                  (x0 + bar-w / 2, h + 0.56),
                  (x0 + bar-w / 2, badge-y - 0.05),
                  stroke: (paint: col-ch, thickness: 0.8pt, dash: "dotted"),
                )
                content(
                  (x0 + bar-w / 2, badge-y),
                  box(
                    fill: surface-green,
                    stroke: 0.75pt + col-ch,
                    radius: 4pt,
                    inset: (x: 4.5pt, y: 2pt),
                  )[
                    #text(size: 9pt, weight: "bold", fill: col-ch)[#sp-str]
                  ],
                  anchor: "south",
                )
              }
            }
            content(
              (gx + 1.47, -0.58),
              align(center, text(
                size: 10.5pt,
                weight: "bold",
                fill: ink,
                slbl,
              )),
              anchor: "center",
            )
          }
        })
      ]
    ],
    // Правая панель: 3 сжатых научных вывода
    [
      #card(fill: surface-green, accent: col-ch, inset: 11pt)[
        #text(
          size: 15pt,
          weight: "bold",
          fill: col-ch,
        )[Просадка `CH-Potentials`: #fmt-x(t03-ch.speedup_time_p50, digits: 1) → #fmt-x(t18-ch.speedup_time_p50, digits: 2)]
        #v(0.12cm)
        #text(size: 14pt, fill: ink)[
          В 18:30 реальный вес $f_e (tau)$ отрывается от нижней границы $underline(w)(e)$, и число раскрытий растёт с *#fmt-int(float(t03-ch.settled_p50))* до *#fmt-int(float(t18-ch.settled_p50))*.
        ]
      ]

      #v(0.32cm)

      #card(fill: surface-blue, accent: col-alt8, inset: 11pt)[
        #text(
          size: 15pt,
          weight: "bold",
          fill: misis-navy,
        )[Парадокс ориентиров в час пик]
        #v(0.12cm)
        #text(size: 14pt, fill: ink)[
          В 18:30 `ALT-F8` (*#fmt-dec(t18-f8.p50_ms, digits: 2) мс*) обгоняет `ALT-F16` (*#fmt-dec(t18-f16.p50_ms, digits: 2) мс*): 16 ориентиров убирают лишь 12~% раскрытий, но удваивают чтение памяти на дугу.
        ]
      ]

      #v(0.32cm)

      #card(fill: rgb("#f5f3ff"), accent: col-ml, inset: 11pt)[
        #text(size: 15pt, weight: "bold", fill: col-ml)[Главный вывод для ВКР]
        #v(0.12cm)
        #text(size: 14pt, fill: ink)[
          Потенциал статических нижних границ $underline(w)$ исчерпан: для удержания суб-мс в пик нужны `CATCHUp` и `GNN`-поправка к `CH-Potentials`.
        ]
      ]
    ],
  )
]

// ============================================================================
// СЛАЙД 10 — ПРЕДОБРАБОТКА, ПАМЯТЬ И НАДЁЖНОСТЬ
// ============================================================================
#let mem-ratio = float(prep-f16.memory_mib) / float(prep-ch.memory_mib)

#content-slide(
  section: "09 · Ресурсы и надёжность",
  title: "Предобработка, память индексов и верификация",
)[
  #grid(
    columns: (1.25fr, 1fr),
    column-gutter: 0.6cm,
    align: top,
    // Левая панель: таблица + визуальная шкала памяти из preprocessing.csv
    [
      #text(
        size: 15.5pt,
        weight: "bold",
        fill: misis-navy,
      )[Затраты предобработки (`preprocessing.csv`, 5 прогонов)]
      #v(0.2cm)
      #set text(size: 14pt)
      #table(
        columns: (0.95fr, 1.05fr, 0.95fr, 1.35fr),
        inset: (x: 8pt, y: 8pt),
        stroke: (x, y) => (
          bottom: if y == 0 { 1.3pt + misis-navy } else { 0.6pt + border },
          top: if y == 0 { 1.1pt + misis-navy } else { none },
        ),
        fill: (_, y) => if y == 0 { misis-navy } else if y == 4 {
          surface-green
        } else if calc.odd(y) { white } else { surface },
        align: (left, right, right, right),
        table.header(
          text(fill: white, weight: "bold")[Индекс],
          text(fill: white, weight: "bold")[Медиана, мс],
          text(fill: white, weight: "bold")[Память, МиБ],
          text(fill: white, weight: "bold")[Структура],
        ),
        [`ALT-F8`],
        [#fmt-dec(prep-f8.median_ms, digits: 1)],
        [#fmt-dec(prep-f8.memory_mib, digits: 2)],
        [#prep-f8.landmarks ориентиров],

        [`ALT-F16`],
        [#fmt-dec(prep-f16.median_ms, digits: 1)],
        [#fmt-dec(prep-f16.memory_mib, digits: 2)],
        [#prep-f16.landmarks ориентиров],

        [`ALT-R16`],
        [#fmt-dec(prep-r16.median_ms, digits: 1)],
        [#fmt-dec(prep-r16.memory_mib, digits: 2)],
        [#prep-r16.landmarks ориентиров],

        [*`ChIndex`*],
        [*#fmt-dec(prep-ch.median_ms, digits: 1)*],
        [*#fmt-dec(prep-ch.memory_mib, digits: 2)*],
        [*#fmt-int(int(prep-ch.shortcuts)) шорткатов*],
      )

      #v(0.32cm)

      // Горизонтальное сравнение памяти (полностью внутри карточки)
      #card(fill: surface, inset: 11pt)[
        #text(size: 14pt, weight: "bold", fill: misis-navy)[
          Потребление памяти: `ChIndex` в #fmt-x(mem-ratio, digits: 1) компактнее `ALT-16`
        ]
        #v(0.18cm)
        #cetz.canvas(length: 1cm, {
          import cetz.draw: *
          let max-m = 45.0
          let max-w = 7.7
          let bars = (
            ("ALT-F16 / R16", float(prep-f16.memory_mib), col-alt),
            ("ALT-F8", float(prep-f8.memory_mib), col-alt8),
            ("ChIndex (CH)", float(prep-ch.memory_mib), col-ch),
          )
          for (i, (lbl, mval, col)) in bars.enumerate() {
            let y = (2 - i) * 0.86
            let w = mval / max-m * max-w
            content(
              (0, y + 0.24),
              text(size: 11pt, weight: "bold", fill: ink, lbl),
              anchor: "west",
            )
            rect(
              (3.2, y + 0.04),
              (3.2 + w, y + 0.48),
              fill: col,
              stroke: none,
              radius: 0.1,
            )
            content(
              (3.38 + w, y + 0.25),
              text(
                size: 11pt,
                weight: "bold",
                fill: col,
              )[#fmt-dec(mval, digits: 2) МиБ],
              anchor: "west",
            )
          }
        })
      ]
    ],
    // Правая панель: верификация из summary.json и контроль качества
    [
      #text(
        size: 15.5pt,
        weight: "bold",
        fill: misis-navy,
      )[Надёжность и проверка корректности]
      #v(0.2cm)

      #card(fill: surface-green, accent: col-ch, inset: 12pt)[
        #grid(
          columns: (auto, 1fr),
          column-gutter: 0.45cm,
          align: horizon,
          text(size: 26pt, weight: "bold", fill: col-ch)[#fmt-int(
            verif.verified_queries,
          )],
          text(size: 14.5pt)[
            *ускоренных запросов проверено*\
            #text(
              size: 13pt,
              fill: muted,
            )[и #fmt-int(verif.baseline_verified_queries) базовых `TD-Dijkstra` (`summary.json`)]
          ],
        )
        #v(0.18cm)
        #box(
          fill: white,
          stroke: 0.7pt + col-ch.lighten(55%),
          radius: 6pt,
          inset: (x: 8pt, y: 5pt),
          width: 100%,
        )[
          #align(center)[
            #text(size: 12.2pt, weight: "bold", fill: col-ch)[
              `max_diff` = #fmt-dec(verif.max_arrival_diff_ms, digits: 1)~мс · `failed_checks` = #verif.failed_checks · `verify_route` 100~%
            ]
          ]
        ]
      ]

      #v(0.32cm)

      #card(fill: white, accent: misis-navy, inset: 12pt)[
        #text(
          size: 15.5pt,
          weight: "bold",
          fill: misis-navy,
        )[Многоуровневое тестирование]
        #v(0.12cm)
        #set text(size: 14.5pt)
        - *257 тестов* (`unit`, золотые графы, `proptest` против точного `BigRational` и полного перебора).
        - *Мутационное тестирование `cargo mutants`* подтверждает отсутствие формальных тестов.
        - *Защита данных:* CRC32 снимка + SHA-256 бинарных кэшей `AltIndex` / `ChIndex`.
      ]
    ],
  )
]

// ============================================================================
// СЛАЙД 11 — ЖИВОЙ ВЕБ-ВИЗУАЛИЗАТОР МОСКВЫ
// ============================================================================
#content-slide(
  section: "10 · Практическая демонстрация",
  title: "Интерактивный веб-визуализатор дорожной сети Москвы",
)[
  #grid(
    columns: (1.92fr, 1fr),
    column-gutter: 0.55cm,
    align: horizon,
    // Левая панель: живой скриншот (1440×900, сохранён целиком без обрезки)
    box(
      fill: white,
      stroke: 1.1pt + border-strong,
      radius: 8pt,
      inset: 3pt,
      clip: true,
      image("assets/web-demo.png", width: 100%),
    ),
    // Правая панель: 3 короткие выноски к кадру
    [
      #card(fill: surface-green, accent: col-ch, inset: 11pt)[
        #text(size: 14.5pt, weight: "bold", fill: col-ch)[
          1. Сжатие облака `SearchSpace`
        ]
        #v(0.1cm)
        #text(size: 13.8pt, fill: ink)[
          *Строгино — Выхино (08:30):*\
          #text(fill: col-dijk, weight: "bold")[166 639] → #text(fill: col-alt, weight: "bold")[33 826] → #text(fill: col-ch, weight: "bold")[4 862] раскр.\
          *14,8×* быстрее (30,9 → 2,1 мс), *34,3×* меньше вершин, #text(fill: col-ch, weight: "bold")[3/3 ✓].
        ]
      ]

      #v(0.28cm)

      #card(fill: surface-blue, accent: misis-blue, inset: 11pt)[
        #text(size: 14.5pt, weight: "bold", fill: misis-navy)[
          2. Смена маршрута на МКАД
        ]
        #v(0.1cm)
        #text(size: 13.8pt, fill: ink)[
          Ночью 03:00 — 31,7~км напрямик через центр (35,1~мин); утром 08:30 — объезд 56,0~км по МКАД (40,5~мин, совпадение дуг *3,6~%*).
        ]
      ]

      #v(0.28cm)

      #card(fill: surface, accent: misis-navy, inset: 11pt)[
        #text(size: 14.5pt, weight: "bold", fill: misis-navy)[
          3. Режим живого показа
        ]
        #v(0.1cm)
        #text(size: 13.8pt, fill: ink)[
          `axum` + `MapLibre GL JS` без API-ключей, тёплый старт *0,31 с* из дискового кэша, клик A → B и ползунок 00:00–23:55.
        ]
      ]
    ],
  )
]

// ============================================================================
// СЛАЙД 12 — ИТОГИ 7-ГО СЕМЕСТРА И ПЛАН ВКР (8-Й СЕМЕСТР)
// ============================================================================
#content-slide(
  section: "11 · Выводы и план ВКР",
  title: "Итоги 7-го семестра и дорожная карта ВКР (8-й семестр)",
)[
  #grid(
    columns: (1.08fr, 1fr),
    column-gutter: 0.65cm,
    align: top,
    // Левая колонка: 4 чётких результата 7-го семестра
    card(fill: surface, accent: col-ch, inset: 13pt, height: 10.65cm)[
      #pill(bg: surface-green, fg: col-ch)[ВЫПОЛНЕНО В 7-М СЕМЕСТРЕ (НИР)]
      #v(0.26cm)
      #set text(size: 15pt)
      + *Ядро и реальные данные:* `road-graph` (FIFO `f64` мс, `EpochTable`) и снимок Москвы (#fmt-int(manifest.node_count) вершин, калибровка по 21~млн GPS-наблюдений Яндекса).
      + *Точные ускорения:* `TD-Dijkstra`, `TD-ALT` (строгие тупики) и `CH-Potentials` (*0,55 с*, *10,45 МиБ*, до *#fmt-x(r-03-ch17.speedup_time_p50, digits: 1)* ночью и *#fmt-x(t18-ch.speedup_time_p50, digits: 2)* в пик).
      + *Стенд и 100~% верификация:* `harness` с манифестом чистого git, *#fmt-int(verif.verified_queries)* ускоренных запросов с 0,0~мс расхождения, *257 тестов*.
      + *Веб-визуализатор Москвы:* интерактивная карта облаков `SearchSpace` и смены маршрутов «Ночь vs Пик» (готов к показу).
    ],
    // Правая колонка: 3 конкретных шага 8-го семестра (ВКР)
    card(fill: surface-blue, accent: misis-blue, inset: 13pt, height: 10.65cm)[
      #pill(bg: misis-blue, fg: white)[ПЛАН 8-ГО СЕМЕСТРА (ВКР)]
      #v(0.26cm)
      #set text(size: 15pt)
      + *Иерархическая ветка (`CCH` / `CATCHUp`):* быстрая кастомизация весов при смене пробок и управляемое упрощение TTF ($epsilon_("approx")$) для суб-мс в часы пик.
      + *Гибридная ML-ветка (`GNN` + конформ. калибровка):* офлайн `GraphSAGE` / `GAT` → наносекундный Rust-скорер поверх `CH-Potentials` с асимметричным pinball loss и гарантией $PP(op("err") <= epsilon) >= 1 - alpha$.
      + *Итоговый Pareto-фронт:* сопоставление всех классов алгоритмов на едином движке по времени запроса, памяти и точности.
    ],
  )

  #v(0.35cm)

  #box(
    width: 100%,
    fill: misis-navy,
    radius: 8pt,
    inset: (x: 16pt, y: 10pt),
  )[
    #grid(
      columns: (1fr, auto),
      align: (horizon + left, horizon + right),
      text(size: 16pt, weight: "bold", fill: white)[
        Спасибо за внимание! Готов ответить на вопросы и показать веб-визуализатор.
      ],
      text(size: 13pt, fill: misis-cyan)[
        Мичков Е.В. · БПМ-23-РК-1
      ],
    )
  ]
]
