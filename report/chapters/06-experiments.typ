#import "@preview/cetz:0.3.4"
#import "../lib/sources.typ": src
#import "../lib/template.typ": gost-table

#let manifest = json("/results/moscow-v1/manifest.json")
#let summary = json("/results/moscow-v1/summary.json")
#let shifts = json("/results/moscow-v1/route_shifts.json")
#let prep-rows = csv(
  "/results/moscow-v1/preprocessing.csv",
  row-type: dictionary,
)
#let rank-rows = csv("/results/moscow-v1/ranks.csv", row-type: dictionary)
#let tod-rows = csv("/results/moscow-v1/time_of_day.csv", row-type: dictionary)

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

#let find-tod(slice-name, alg) = tod-rows.find(r => (
  r.slice == slice-name and r.algorithm == alg
))

#let find-rank(slice-name, exp-str, alg) = rank-rows.find(r => (
  r.slice == slice-name and r.rank_exp == exp-str and r.algorithm == alg
))

#let find-prep(alg) = prep-rows.find(r => r.algorithm == alg)

#let shift-cmp(base, target) = shifts.comparisons.find(c => (
  c.base_slice == base and c.target_slice == target
))

#let verif = summary.verification
#let prep-ch = find-prep("td_ch_potentials")
#let prep-f8 = find-prep("td_alt_f8")
#let prep-f16 = find-prep("td_alt_f16")
#let prep-r16 = find-prep("td_alt_r16")
#let tod-ch-night = find-tod("03:00", "td_ch_potentials")
#let tod-ch-morn = find-tod("08:30", "td_ch_potentials")
#let tod-ch-day = find-tod("14:00", "td_ch_potentials")
#let tod-ch-eve = find-tod("18:30", "td_ch_potentials")
#let tod-dijk-night = find-tod("03:00", "td_dijkstra")
#let tod-dijk-eve = find-tod("18:30", "td_dijkstra")
#let tod-f8-night = find-tod("03:00", "td_alt_f8")
#let tod-f16-night = find-tod("03:00", "td_alt_f16")
#let tod-f8-eve = find-tod("18:30", "td_alt_f8")
#let tod-f16-eve = find-tod("18:30", "td_alt_f16")
#let tod-r16-eve = find-tod("18:30", "td_alt_r16")
#let r17-ch-night = find-rank("03:00", "17", "td_ch_potentials")
#let r17-dijk-night = find-rank("03:00", "17", "td_dijkstra")
#let r17-ch-eve = find-rank("18:30", "17", "td_ch_potentials")
#let r17-dijk-eve = find-rank("18:30", "17", "td_dijkstra")
#let r17-f8-eve = find-rank("18:30", "17", "td_alt_f8")
#let r17-f16-eve = find-rank("18:30", "17", "td_alt_f16")
#let cmp-eve = shift-cmp("03:00", "18:30")
#let cmp-morn = shift-cmp("03:00", "08:30")
#let cmp-day = shift-cmp("03:00", "14:00")

= Проведённые исследования и анализ результатов

== Набор данных Москвы и верификация представления времени

Для экспериментальной проверки подготовлен снимок дорожной сети Москвы и ближнего Подмосковья (вырезка OpenStreetMap BBBike, квадрат $55","45..56","05^degree$ с. ш., $37","20..38","00^degree$ в. д.). После фильтрации автодорог и публичных внутриквартальных проездов, сжатия промежуточных узлов степени два (с выносом полилиний в слой ArcGeometry) и выделения наибольшей сильно связной компоненты получен граф из #fmt-int(manifest.node_count) вершин и #fmt-int(manifest.arc_count) дуг (средняя исходящая степень #fmt-ru(manifest.arc_count / manifest.node_count, digits: 2)). Доля дуг с непостоянной кусочно-линейной TTF составляет #fmt-int(manifest.dynamic_arc_count) дуг (#fmt-ru(manifest.dynamic_arc_share_pct, digits: 1)~%), что сопоставимо с коммерческой сетью Ger17 (29,2~%) #src("strasser2021catchup"). Суточные 30-минутные кривые замедления по восьми категориям дорог извлечены из стратифицированной выборки 960 сегментов (21,04 млн будничных 5-минутных GPS-наблюдений за четыре месяца) датасета Yandex Research и ВШЭ city-traffic-L #src("velikonivtsev2025"), дополнены маятниковой и радиальной модуляцией (seed = #manifest.seed) и приведены к строгому FIFO. Полные реквизиты прогона и таблицы замеров приведены в приложении Б.

Выбор арифметики двойной точности (ADR 0001) подтверждён отдельным численным экспериментом против точного рационального эталона (BigRational) на строго FIFO-функциях по 24 точки излома на дугу. На цепочке последовательных композиций link длиной до 256 дуг максимальная погрешность представления f64 не превысила $1","75 dot 10^(-7)$ мс против 11,958 мс у целых миллисекунд, а единственное нарушение монотонности FIFO в f64 составило $1","49 dot 10^(-8)$ мс (один младший разряд мантиссы на масштабе суток). На комбинации восьми параллельных 8-рёберных цепочек link с последующим слиянием merge (около 1~615 точек излома) ошибка f64 составила $1","46 dot 10^(-9)$ мс против 2,163 мс у целых миллисекунд при нуле нарушений FIFO. Это подтвердило использование целых миллисекунд на границе снимка и f64 с явной направленной коррекцией fifoize внутри алгоритмов.

В итоговом прогоне стенда harness проверены все #fmt-int(verif.baseline_verified_queries) эталонных запросов TD-Dijkstra и #fmt-int(verif.verified_queries) ускоренных запросов (TD-ALT-F8, TD-ALT-F16, TD-ALT-R16 и CH-Potentials по 200 парам на пяти рангах в двух срезах и 500 парам на четырёх срезах). Сертификат verify\_route и дифференциальная сверка зафиксировали #verif.failed_checks ошибок и максимальное расхождение времени прибытия #fmt-ru(verif.max_arrival_diff_ms, digits: 1) мс (0~% ошибки при допуске $10^(-6)$ мс).

== Результаты замеров по рангам, времени суток и анализ ограничений

Сводные характеристики предобработки, памяти и задержки запросов на 500 случайных парах вершин (таблица @tab-summary) выявляют двукратное преимущество статической иерархии сжатий по памяти при сохранении субсекундного времени построения. Построение ChIndex (#fmt-int(int(prep-ch.shortcuts)) шорткатов) занимает #fmt-ru(float(prep-ch.median_ms), digits: 1) мс (медиана по пяти прогонам) и требует #fmt-ru(float(prep-ch.memory_mib), digits: 2) МиБ (#fmt-ru(float(prep-ch.memory_bytes) / manifest.node_count, digits: 1) Б/верш.) — в #fmt-ru(float(prep-f16.memory_bytes) / float(prep-ch.memory_bytes), digits: 1) раза меньше, чем ALT-F16 (#fmt-ru(float(prep-f16.memory_mib), digits: 2) МиБ, #fmt-ru(float(prep-f16.memory_bytes) / manifest.node_count, digits: 0) Б/верш., #fmt-ru(float(prep-f16.median_ms), digits: 1) мс), и в #fmt-ru(float(prep-f8.memory_bytes) / float(prep-ch.memory_bytes), digits: 1) раза меньше, чем ALT-F8 (#fmt-ru(float(prep-f8.memory_mib), digits: 2) МиБ, #fmt-ru(float(prep-f8.median_ms), digits: 1) мс).

#[
  #set text(size: 9.5pt, hyphenate: true)
  #gost-table(
    columns: (1.2fr, 0.85fr, 1.05fr, 1.1fr, 1.1fr, 1.05fr),
    align: (left, right, right, right, right, right),
    caption: [Сводные показатели предобработки, памяти и ускорения на сети Москвы (500 пар)],
    label-name: "tab-summary",
    header: (
      [Алгоритм],
      [Предобр., мс],
      [Память, МиБ (#box[Б/верш.])],
      [03:00: p50, мс (ускор.)],
      [18:30: p50, мс (ускор.)],
      [18:30: вершин (сокращ.)],
    ),
    ..(
      "td_dijkstra",
      "td_alt_f8",
      "td_alt_f16",
      "td_alt_r16",
      "td_ch_potentials",
    )
      .map(alg => {
        let names = (
          td_dijkstra: "TD-Dijkstra",
          td_alt_f8: "TD-ALT-F8",
          td_alt_f16: "TD-ALT-F16",
          td_alt_r16: "TD-ALT-R16",
          td_ch_potentials: "CH-Potentials",
        )
        let pr = find-prep(alg)
        let tn = find-tod("03:00", alg)
        let te = find-tod("18:30", alg)
        let prep-str = if pr == none { "0,0" } else {
          fmt-ru(float(pr.median_ms), digits: 1)
        }
        let mem-str = if pr == none { "0,00 (0)" } else {
          (
            fmt-ru(float(pr.memory_mib), digits: 2)
              + " ("
              + fmt-ru(float(pr.memory_bytes) / manifest.node_count, digits: 0)
              + ")"
          )
        }
        (
          [#names.at(alg)],
          [#prep-str],
          [#mem-str],
          [#fmt-ru(float(tn.p50_ms), digits: 2) (#fmt-ru(float(tn.speedup_time_p50), digits: 2)x)],
          [#fmt-ru(float(te.p50_ms), digits: 2) (#fmt-ru(float(te.speedup_time_p50), digits: 2)x)],
          [#fmt-int(float(te.settled_p50)) (#fmt-ru(float(te.speedup_settled_p50), digits: 1)x)],
        )
      })
      .flatten(),
  )
]

Зависимость медианного времени запроса от масштаба маршрута (ранги Дейкстры $2^(10) dots 2^(17)$) приведена на рисунке @fig-ranks. Ночью в 03:00, когда веса дуг близки к нижним границам свободного потока, CH-Potentials масштабируется почти полого: от #fmt-ru(float(find-rank("03:00", "10", "td_ch_potentials").p50_ms), digits: 3) мс на ранге $2^(10)$ до #fmt-ru(float(r17-ch-night.p50_ms), digits: 3) мс на ранге $2^(17)$ против #fmt-ru(float(r17-dijk-night.p50_ms), digits: 2) мс у TD-Dijkstra, что даёт ускорение в #fmt-ru(float(r17-ch-night.speedup_time_p50), digits: 1) раза по времени и сокращение пространства поиска в #fmt-ru(float(r17-ch-night.speedup_settled_p50), digits: 1) раза (#fmt-ru(float(r17-ch-night.settled_p50), digits: 1) раскрытых вершин против #fmt-int(float(r17-dijk-night.settled_p50))). На случайных парах в 03:00 ускорение CH-Potentials достигает #fmt-ru(float(tod-ch-night.speedup_time_p50), digits: 1) раза (#fmt-ru(float(tod-ch-night.p50_ms), digits: 3) мс против #fmt-ru(float(tod-dijk-night.p50_ms), digits: 2) мс, сокращение раскрытий в #fmt-ru(float(tod-ch-night.speedup_settled_p50), digits: 1) раза).

#figure(
  kind: image,
  caption: [Медианное время запроса по рангам Дейкстры ночью (03:00) и в вечерний пик (18:30)],
  {
    set text(font: "Times New Roman", size: 8.5pt)
    cetz.canvas(length: 1cm, {
      import cetz.draw: *

      let series-spec = (
        (
          alg: "td_dijkstra",
          label: "TD-Dijkstra",
          color: rgb("#222222"),
          dash: none,
          mark: "square",
        ),
        (
          alg: "td_alt_f16",
          label: "TD-ALT-F16",
          color: rgb("#c0392b"),
          dash: "dashed",
          mark: "triangle",
        ),
        (
          alg: "td_alt_f8",
          label: "TD-ALT-F8",
          color: rgb("#d97706"),
          dash: "dotted",
          mark: "diamond",
        ),
        (
          alg: "td_ch_potentials",
          label: "CH-Potentials",
          color: rgb("#1f4e79"),
          dash: none,
          mark: "circle",
        ),
      )
      let exps = ("10", "12", "14", "16", "17")
      let y-min-log = calc.log(0.02, base: 10)
      let y-max-log = calc.log(30.0, base: 10)

      let draw-marker(px, py, kind, col) = {
        if kind == "circle" {
          circle((px, py), radius: 0.075, fill: col, stroke: none)
        } else if kind == "square" {
          rect(
            (px - 0.065, py - 0.065),
            (px + 0.065, py + 0.065),
            fill: col,
            stroke: none,
          )
        } else if kind == "diamond" {
          line(
            (px, py + 0.09),
            (px + 0.08, py),
            (px, py - 0.09),
            (px - 0.08, py),
            close: true,
            fill: col,
            stroke: none,
          )
        } else {
          line(
            (px, py + 0.085),
            (px + 0.08, py - 0.065),
            (px - 0.08, py - 0.065),
            close: true,
            fill: col,
            stroke: none,
          )
        }
      }

      let draw-panel(x0, slice-name, panel-title, show-y-label) = {
        let pw = 6.5
        let ph = 4.6
        let y0 = 1.15
        content((x0 + pw / 2, y0 + ph + 0.32), text(
          size: 9pt,
          weight: "bold",
        )[#panel-title])
        rect((x0, y0), (x0 + pw, y0 + ph), stroke: 0.6pt + black, fill: white)

        let y-ticks = (0.03, 0.1, 0.3, 1.0, 3.0, 10.0, 30.0)
        for val in y-ticks {
          let ly = (
            y0
              + ph
                * (calc.log(val, base: 10) - y-min-log)
                / (y-max-log - y-min-log)
          )
          line((x0, ly), (x0 + pw, ly), stroke: 0.35pt + rgb("#dcdcdc"))
          line((x0 - 0.08, ly), (x0, ly), stroke: 0.5pt + black)
          let lbl = if val >= 1.0 { str(int(val)) } else if (
            val == 0.1 or val == 0.3
          ) {
            fmt-ru(val, digits: 1)
          } else { fmt-ru(val, digits: 2) }
          content((x0 - 0.14, ly), anchor: "east", text(size: 7.5pt)[#lbl])
        }
        if show-y-label {
          content((x0 - 0.92, y0 + ph / 2), angle: 90deg, text(
            size: 8.5pt,
          )[Время p50, мс (лог. шкала)])
        }

        let x-pos(e-str) = {
          let e = float(e-str)
          x0 + 0.45 + (pw - 0.9) * (e - 10.0) / 7.0
        }
        for e-str in exps {
          let px = x-pos(e-str)
          line((px, y0), (px, y0 + ph), stroke: 0.35pt + rgb("#eeeeee"))
          line((px, y0 - 0.08), (px, y0), stroke: 0.5pt + black)
          content((px, y0 - 0.28), text(size: 8pt)[$2^(#e-str)$])
        }
        content((x0 + pw / 2, y0 - 0.68), text(size: 8.5pt)[Ранг Дейкстры])

        for s in series-spec {
          let pts = ()
          for e-str in exps {
            let row = find-rank(slice-name, e-str, s.alg)
            let v = float(row.p50_ms)
            let px = x-pos(e-str)
            let py = (
              y0
                + ph
                  * (calc.log(v, base: 10) - y-min-log)
                  / (y-max-log - y-min-log)
            )
            pts.push((px, py))
          }
          let st = if s.dash == none { 1.15pt + s.color } else {
            (paint: s.color, thickness: 1.15pt, dash: s.dash)
          }
          line(..pts, stroke: st)
          for p in pts {
            draw-marker(p.at(0), p.at(1), s.mark, s.color)
          }
        }

        let r-d = find-rank(slice-name, "17", "td_dijkstra")
        let r-c = find-rank(slice-name, "17", "td_ch_potentials")
        let xd = x-pos("17")
        let yd = (
          y0
            + ph
              * (calc.log(float(r-d.p50_ms), base: 10) - y-min-log)
              / (y-max-log - y-min-log)
        )
        let yc = (
          y0
            + ph
              * (calc.log(float(r-c.p50_ms), base: 10) - y-min-log)
              / (y-max-log - y-min-log)
        )
        let spd-val = float(r-c.speedup_time_p50)
        let spd = if spd-val >= 10.0 { fmt-ru(spd-val, digits: 1) + "x" } else {
          fmt-ru(spd-val, digits: 2) + "x"
        }
        line(
          (xd + 0.16, yc),
          (xd + 0.16, yd),
          stroke: 0.65pt + rgb("#1f4e79"),
          mark: (start: "|", end: "|", size: 0.08),
        )
        let lbl-y = if slice-name == "03:00" { yc + 0.30 * (yd - yc) } else {
          yc - 0.36
        }
        let lbl-x = if slice-name == "03:00" { xd + 0.06 } else { xd + 0.24 }
        content(
          (lbl-x, lbl-y),
          anchor: "east",
          box(fill: white, inset: (x: 2pt, y: 1pt), radius: 1pt, text(
            size: 7.5pt,
            fill: rgb("#1f4e79"),
            weight: "bold",
          )[#spd]),
        )
      }

      draw-panel(1.15, "03:00", [Ночь (03:00, свободный поток)], true)
      draw-panel(8.95, "18:30", [Вечерний пик (18:30, заторы)], false)

      let leg-y = 0.1
      let leg-xs = (1.3, 5.0, 8.6, 12.1)
      for (i, s) in series-spec.enumerate() {
        let lx = leg-xs.at(i)
        let st = if s.dash == none { 1.2pt + s.color } else {
          (paint: s.color, thickness: 1.2pt, dash: s.dash)
        }
        line((lx, leg-y), (lx + 0.65, leg-y), stroke: st)
        draw-marker(lx + 0.325, leg-y, s.mark, s.color)
        content((lx + 0.8, leg-y), anchor: "west", text(size: 8.5pt)[#s.label])
      }
    })
  },
) <fig-ranks>

В часы пик картина качественно меняется (рисунки @fig-ranks и @fig-tod). В 18:30 средняя длительность поездок по 500 парам возрастает на #fmt-ru(cmp-eve.travel_time_increase_pct_mean, digits: 1)~% относительно 03:00 (квантиль p95 — #fmt-ru(cmp-eve.travel_time_increase_pct_p95, digits: 1)~%, максимум — #fmt-ru(cmp-eve.travel_time_increase_pct_max, digits: 1)~%; утром в 08:30 — на #fmt-ru(cmp-morn.travel_time_increase_pct_mean, digits: 1)~%, днём в 14:00 — на #fmt-ru(cmp-day.travel_time_increase_pct_mean, digits: 1)~%). Поскольку CH-Potentials и TD-ALT опираются на статические нижние границы $underline(w)$, рост заторов расширяет зазор между оценкой и реальным временем проезда. В результате ускорение CH-Potentials на случайных парах падает с #fmt-ru(float(tod-ch-night.speedup_time_p50), digits: 1) раза в 03:00 до #fmt-ru(float(tod-ch-morn.speedup_time_p50), digits: 2) раза в 08:30 (#fmt-ru(float(tod-ch-morn.p50_ms), digits: 2) мс), #fmt-ru(float(tod-ch-day.speedup_time_p50), digits: 2) раза в 14:00 (#fmt-ru(float(tod-ch-day.p50_ms), digits: 2) мс) и #fmt-ru(float(tod-ch-eve.speedup_time_p50), digits: 2) раза в 18:30 (#fmt-ru(float(tod-ch-eve.p50_ms), digits: 2) мс против #fmt-ru(float(tod-dijk-eve.p50_ms), digits: 2) мс), а на дальних запросах ранга $2^(17)$ в 18:30 — до #fmt-ru(float(r17-ch-eve.speedup_time_p50), digits: 2) раза (#fmt-ru(float(r17-ch-eve.p50_ms), digits: 2) мс против #fmt-ru(float(r17-dijk-eve.p50_ms), digits: 2) мс). Тем самым на сети Москвы количественно воспроизведён предел статических потенциалов из работы #src("strasser2022chpot").

#figure(
  kind: image,
  caption: [Зависимость медианного времени запроса и числа раскрытых вершин от времени суток (500 пар)],
  {
    set text(font: "Times New Roman", size: 8.5pt)
    cetz.canvas(length: 1cm, {
      import cetz.draw: *

      let slices = ("03:00", "08:30", "14:00", "18:30")
      let bars-spec = (
        (alg: "td_dijkstra", label: "TD-Dijkstra", fill: rgb("#4a5568")),
        (alg: "td_alt_f16", label: "TD-ALT-F16", fill: rgb("#c0392b")),
        (alg: "td_alt_f8", label: "TD-ALT-F8", fill: rgb("#e69f00")),
        (alg: "td_ch_potentials", label: "CH-Potentials", fill: rgb("#1f4e79")),
      )

      let draw-bars(
        x0,
        panel-title,
        y-label,
        max-val,
        y-ticks,
        getter,
        is-log,
      ) = {
        let pw = 6.45
        let ph = 4.35
        let y0 = 1.22
        content((x0 + pw / 2, y0 + ph + 0.32), text(
          size: 9pt,
          weight: "bold",
        )[#panel-title])
        rect((x0, y0), (x0 + pw, y0 + ph), stroke: 0.6pt + black, fill: white)

        let y-min-l = calc.log(100.0, base: 10)
        let y-max-l = calc.log(200000.0, base: 10)
        let map-y(v) = if is-log {
          y0 + ph * (calc.log(v, base: 10) - y-min-l) / (y-max-l - y-min-l)
        } else {
          y0 + ph * v / max-val
        }

        for tk in y-ticks {
          let ly = map-y(tk.at(0))
          line((x0, ly), (x0 + pw, ly), stroke: 0.35pt + rgb("#dcdcdc"))
          line((x0 - 0.08, ly), (x0, ly), stroke: 0.5pt + black)
          content((x0 - 0.14, ly), anchor: "east", text(size: 7.5pt)[#tk.at(1)])
        }
        content((x0 - 0.92, y0 + ph / 2), angle: 90deg, text(
          size: 8.5pt,
        )[#y-label])

        let group-w = pw / 4.0
        let bw = 0.28
        let gap = 0.05
        for (gi, sl) in slices.enumerate() {
          let cx = x0 + group-w * (gi + 0.5)
          content((cx, y0 - 0.28), text(size: 8pt)[#sl])
          let total-w = 4 * bw + 3 * gap
          let start-x = cx - total-w / 2.0
          for (bi, spec) in bars-spec.enumerate() {
            let row = find-tod(sl, spec.alg)
            let v = getter(row)
            let bx = start-x + bi * (bw + gap)
            let top-y = map-y(v)
            rect(
              (bx, y0),
              (bx + bw, top-y),
              fill: spec.fill,
              stroke: 0.35pt + black,
            )
          }
        }
        content((x0 + pw / 2, y0 - 0.64), text(size: 8.5pt)[Срез суток])
      }

      draw-bars(
        1.15,
        [Медианное время запроса p50],
        [Время p50, мс],
        13.5,
        ((0.0, "0"), (3.0, "3"), (6.0, "6"), (9.0, "9"), (12.0, "12")),
        r => float(r.p50_ms),
        false,
      )
      draw-bars(
        9.0,
        [Раскрытые вершины (лог. шкала)],
        [Раскрытий, шт.],
        200000.0,
        (
          (100.0, [$10^2$]),
          (1000.0, [$10^3$]),
          (10000.0, [$10^4$]),
          (100000.0, [$10^5$]),
        ),
        r => float(r.settled_p50),
        true,
      )

      let leg-y = 0.08
      let leg-xs = (1.4, 5.1, 8.7, 12.1)
      for (i, s) in bars-spec.enumerate() {
        let lx = leg-xs.at(i)
        rect(
          (lx, leg-y - 0.1),
          (lx + 0.35, leg-y + 0.1),
          fill: s.fill,
          stroke: 0.35pt + black,
        )
        content((lx + 0.48, leg-y), anchor: "west", text(size: 8.5pt)[#s.label])
      }
    })
  },
) <fig-tod>

Сопоставление двух графиков рисунка @fig-tod вскрывает инженерный эффект, предсказанный в разделе IV.B работы #src("hart1968"): в дневных и пиковых срезах вариант TD-ALT-F8 опережает TD-ALT-F16 по настенному времени. Ночью в 03:00 более тесные 16 ориентиров сокращают число раскрытий на #fmt-ru((1.0 - float(tod-f16-night.settled_p50) / float(tod-f8-night.settled_p50)) * 100.0, digits: 1)~% (#fmt-int(float(tod-f16-night.settled_p50)) против #fmt-int(float(tod-f8-night.settled_p50))), что даёт выигрыш по времени (#fmt-ru(float(tod-f16-night.p50_ms), digits: 2) мс против #fmt-ru(float(tod-f8-night.p50_ms), digits: 2) мс). Однако в 18:30 преимущество ALT-F16 по раскрытиям сужается до #fmt-ru((1.0 - float(tod-f16-eve.settled_p50) / float(tod-f8-eve.settled_p50)) * 100.0, digits: 1)~% (#fmt-int(float(tod-f16-eve.settled_p50)) против #fmt-int(float(tod-f8-eve.settled_p50))), тогда как вызов AltIndex::lower\_bound на каждой релаксированной дуге (более 40 тыс. обращений на запрос) перебирает 16 ориентиров вместо 8 и читает вдвое более широкую строку памяти (256 Б против 128 Б). В итоге в 18:30 ALT-F8 отвечает за #fmt-ru(float(tod-f8-eve.p50_ms), digits: 2) мс против #fmt-ru(float(tod-f16-eve.p50_ms), digits: 2) мс у ALT-F16 и #fmt-ru(float(tod-r16-eve.p50_ms), digits: 2) мс у ALT-R16 (на ранге $2^(17)$ — #fmt-ru(float(r17-f8-eve.p50_ms), digits: 2) мс против #fmt-ru(float(r17-f16-eve.p50_ms), digits: 2) мс). При равном числе ориентиров жадный выбор farthest стабильно превосходит случайный выбор ALT-R16 на всех срезах.

Анализ перестроения маршрутов подтверждает значимость учёта суточной динамики. Из #shifts.total_pairs спаренных запросов на #fmt-ru(shifts.changed_in_any_peak_share_pct, digits: 1)~% пар (#shifts.changed_in_any_peak_pairs из #shifts.total_pairs) оптимальный путь меняется хотя бы в один пик относительно ночи (#fmt-ru(cmp-morn.changed_route_share_pct, digits: 1)~% в 08:30, #fmt-ru(cmp-day.changed_route_share_pct, digits: 1)~% в 14:00, #fmt-ru(cmp-eve.changed_route_share_pct, digits: 1)~% в 18:30; средний рост времени пути в 18:30 составляет #fmt-ru(cmp-eve.travel_time_delta_sec_mean, digits: 0) с, p95 — #fmt-ru(cmp-eve.travel_time_delta_sec_p95, digits: 0) с, а штраф следования ночному маршруту в вечерний пик достигает #fmt-ru(cmp-eve.static_route_penalty_pct_p95, digits: 1)~% в p95). Между утренним (08:30) и вечерним (18:30) пиками меняется #fmt-ru(shifts.changed_morning_vs_evening_share_pct, digits: 1)~% маршрутов (#shifts.changed_morning_vs_evening_pairs из #shifts.total_pairs), что отражает асимметричный маятниковый эффект мегаполиса.

Проведённый эксперимент фиксирует два ограничения и прямо задаёт программу 8-го семестра. Во-первых, профили Москвы откалиброваны по выборке мегаполиса-аналога #src("velikonivtsev2025") без локальных инцидентов; формат NetworkSnapshot готов к прямому подключению полного набора city-traffic-L или выгрузки ЦОДД. Во-вторых, 13-кратное падение ускорения CH-Potentials между ночью (#fmt-ru(float(tod-ch-night.speedup_time_p50), digits: 1)x) и вечерним пиком (#fmt-ru(float(tod-ch-eve.speedup_time_p50), digits: 2)x, до #fmt-ru(float(r17-ch-eve.speedup_time_p50), digits: 2)x на ранге $2^(17)$) обосновывает переход в 8-м семестре к точному алгоритму CATCHUp #src("strasser2021catchup") и гибридной эвристике на офлайн-эмбеддингах GNN с наносекундным скорером поверх CH-Potentials и конформной калибровкой #src("romano2019", "angelopoulos2023").
