#import "../lib/template.typ": section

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

#let prep-ch = prep-rows.find(r => r.algorithm == "td_ch_potentials")
#let tod-ch-night = tod-rows.find(r => (
  r.slice == "03:00" and r.algorithm == "td_ch_potentials"
))
#let tod-ch-eve = tod-rows.find(r => (
  r.slice == "18:30" and r.algorithm == "td_ch_potentials"
))
#let tod-f8-eve = tod-rows.find(r => (
  r.slice == "18:30" and r.algorithm == "td_alt_f8"
))
#let tod-f16-eve = tod-rows.find(r => (
  r.slice == "18:30" and r.algorithm == "td_alt_f16"
))
#let r17-ch-night = rank-rows.find(r => (
  r.slice == "03:00"
    and r.rank_exp == "17"
    and r.algorithm == "td_ch_potentials"
))
#let r17-ch-eve = rank-rows.find(r => (
  r.slice == "18:30"
    and r.rank_exp == "17"
    and r.algorithm == "td_ch_potentials"
))

#section[Выводы]

В 7-м семестре полностью выполнены все пять задач первого этапа исследования:

+ Выполнен обзор 25 проверенных первоисточников (21 иностранная печатная публикация) по пяти осям сравнения и сформулирована математическая постановка TDSP Earliest Arrival, дополненная моделью гибридной эвристики с конечной конформной оценкой несоответствия и четырёхуровневой методикой оценки.
+ На Rust 1.100.1 создан комплекс из шести крейтов (road-graph, network-import, routing, harness, server, xtask) и веб-визуализатор на MapLibre GL JS; раздельные типы Timestamp/Duration (f64) с коррекцией FIFO и таблицей эпох $O(1)$ проверены на рациональном эталоне и property-тестах.
+ Собран снимок сети Москвы (#fmt-int(manifest.node_count) вершин, #fmt-int(manifest.arc_count) дуг, #fmt-int(manifest.dynamic_arc_count) динамических — #fmt-ru(manifest.dynamic_arc_share_pct, digits: 1)~%), откалиброванный по 960 сегментам (21,04 млн наблюдений) датасета city-traffic-L.
+ Проведены воспроизводимые замеры с верификацией #fmt-int(summary.verification.verified_queries) ускоренных запросов (0~% ошибки, расхождение 0,0 мс). Индекс CH строится за #fmt-ru(float(prep-ch.median_ms), digits: 1) мс и занимает #fmt-ru(float(prep-ch.memory_mib), digits: 2) МиБ (в 4,2 раза компактнее ALT-F16). Ускорение CH-Potentials достигает #fmt-ru(float(tod-ch-night.speedup_time_p50), digits: 1)x ночью (#fmt-ru(float(r17-ch-night.speedup_time_p50), digits: 1)x на ранге $2^(17)$), но в пик 18:30 (смена #fmt-ru(shifts.changed_in_any_peak_share_pct, digits: 1)~% маршрутов, #fmt-ru(shifts.changed_morning_vs_evening_share_pct, digits: 1)~% маятниковый эффект) падает до #fmt-ru(float(tod-ch-eve.speedup_time_p50), digits: 2)x (#fmt-ru(float(r17-ch-eve.speedup_time_p50), digits: 2)x на $2^(17)$), а ALT-F8 (#fmt-ru(float(tod-f8-eve.p50_ms), digits: 2) мс) обгоняет ALT-F16 (#fmt-ru(float(tod-f16-eve.p50_ms), digits: 2) мс) из-за стоимости оценки 16 ориентиров.

Приобретены компетенции в инженерии графовых алгоритмов на Rust, обработке геоданных OSM/Parquet, воспроизводимых бенчмарках и конформном предсказании. Цели этапа достигнуты; ограничение калибровки по мегаполису-аналогу и спад CH-Potentials в пик задают план 8-го семестра (ВКР): CCH/TCH/CATCHUp с аппроксимацией TTF ($epsilon_("approx")$), офлайн-обучение GraphSAGE/GAT в PyTorch/PyG с экспортом скорера поверх CH-Potentials, конформная калибровка и Парето-фронт.
