#import "../lib/sources.typ": src
#import "../lib/template.typ": gost-table

= Математическая постановка задачи

== Класс задачи и модель дорожной сети с FIFO-функциями

Задача относится к дискретной комбинаторной оптимизации на динамическом графе — поиску пути самого раннего прибытия (TDSP Earliest Arrival) #src("orda1990", "dean2004")\; в 8-м семестре она дополняется квантильной регрессией на графах и конформной калибровкой #src("romano2019", "angelopoulos2023").

Дорожная сеть задаётся ориентированным мультиграфом $G = (V, E)$ (с параллельными дугами развязок), где $V = {0, dots, n - 1}$, $E = {0, dots, m - 1}$, $op("tail"), op("head") : E -> V$. Моменты времени $cal(T) = [0, +infinity)$ (мс, растут через полночь) отделены от длительностей $cal(D) = [0, +infinity)$ (мс); период $Pi = 86 thin 400 thin 000$ мс. Дуге $e in E$ назначена периодическая FIFO-функция $f_e : cal(T) -> cal(D)_(> 0)$ (@eq-math-fifo):

$
  f_e (tau + Pi) = f_e (tau), quad forall sigma <= tau : sigma + f_e (sigma) <= tau + f_e (tau),
$ <eq-math-fifo>

где $sigma, tau in cal(T)$ — моменты въезда на дугу $e$. Функция $f_e$ — константа $c_e > 0$ или непрерывная кусочно-линейная функция по точкам ${(t_j, y_j)}_(j=0)^(k_e - 1)$ на $[0, Pi)$ с замыканием $(t_(k_e), y_(k_e)) = (t_0 + Pi, y_0)$ и наклоном $(y_(j+1) - y_j)/(t_(j+1) - t_j) >= -1$; границы $underline(w)(e) = min_j y_j$, $overline(w)(e) = max_j y_j$. Погрешности округления после калибровки, $op("link")$ и $op("merge")$ снимаются коррекцией $op("fifoize")_("down")(f) <= f$ и $op("fifoize")_("up")(f) >= f$ с допуском $epsilon_("num") = 10^(-6)$ мс.

== Задача самого раннего прибытия и точные эвристики

Для пути $p = (e_1, dots, e_r) in cal(P)(s, t)$ при отправлении $tau_0 in cal(T)$ время прибытия $op("arr")(p, tau_0) = a_r$ задаётся $a_0 = tau_0$, $a_i = a_(i-1) + f_(e_i)(a_(i-1))$, длительность равна $op("dur")(p, tau_0) = a_r - tau_0$, а целевой критерий имеет вид (@eq-math-ea):

$
  op("EA")(s, t, tau_0) = min_(p in cal(P)(s, t)) op("arr")(p, tau_0), quad p^* in arg min_(p in cal(P)(s, t)) op("arr")(p, tau_0),
$ <eq-math-ea>

где $op("EA")(s, t, tau_0) = +infinity$ при $cal(P)(s, t) = emptyset$. По #src("orda1990", "dean2004") при (@eq-math-fifo) ожидание не улучшает (@eq-math-ea), существует простой оптимальный путь с оптимальными подпутями, и TD-Dijkstra точен.

В TD-A\* ключ очереди равен $d[v] + h_t (v)$. Потенциал $h_t : V -> cal(D) union {+infinity}$ допустим и согласован при $h_t (t) = 0$ и $h_t (u) <= underline(w)(e) + h_t (v)$ для всех $e = (u, v) in E$ #src("hart1968", "delling2009"). В TD-ALT #src("goldberg2005") по $k$ ориентирам $L subset V$ предвычисляются $d_(underline(w))(l, v)$ и $d_(underline(w))(v, l)$; при признаке недостижимости $h_t^("ALT")(v) = +infinity$, иначе (@eq-math-alt):

$
  h_t^("ALT")(v) = max_(l in L) max {0, d_(underline(w))(l, t) - d_(underline(w))(l, v), d_(underline(w))(v, l) - d_(underline(w))(t, l)}.
$ <eq-math-alt>

Для CH-Potentials #src("strasser2022chpot") по весам $underline(w)$ строится статическая CH $G_ell^+ = (V, E_ell^(arrow.t) union E_ell^(arrow.b))$, обратный поиск от $t$ заполняет $B[x]$, а ленивая рекурсия (@eq-math-chpot) возвращает точное $d_(underline(w))(x, t) >= h_t^("ALT")(x)$ (по теореме 4.1 #src("goldberg2005") пространство поиска вложено в TD-ALT при 0 % ошибки):

$
  h_t^("CH")(x) = min { B[x], min_((x, y) in E_ell^(arrow.t)) (underline(w)(x, y) + h_t^("CH")(y)) } = d_(underline(w))(x, t).
$ <eq-math-chpot>

== Формализация гибридной модели 8-го семестра

Поверх CH-Potentials в 8-м семестре вводится обучаемая эвристика (@eq-math-hybrid): офлайн-энкодер (GraphSAGE / GAT #src("hamilton2017")) вычисляет $Z in RR^(n times d)$, вектор $psi(tau)$ кодирует время суток, а скорер $phi_theta$ (обученный на $I_1$ с pinball loss $rho_gamma$, $gamma in (0, 0","5)$ #src("romano2019")) оценивает заторовую надбавку с конформной поправкой $hat(q)_(1 - alpha)$:

$
  hat(h)_t (v, tau) = max { h_t^("CH")(v), h_t^("CH")(v) + phi_theta (z_v, z_t, psi(tau)) - hat(q)_(1 - alpha) }.
$ <eq-math-hybrid>

Пусть $hat(p)_i (q)$ — маршрут гибридного TD-A\* на калибровочном запросе $i in I_("cal")$ при подстановке $q >= 0$ вместо $hat(q)_(1 - alpha)$, а $op("rel_err")(hat(p)) = frac(op("dur")(hat(p), tau_0) - op("dur")(p^*, tau_0), op("dur")(p^*, tau_0))$. Конечная оценка несоответствия $E_i = inf { q >= 0 : op("rel_err")(hat(p)_i (q)) <= epsilon }$ (конечна, так как при $q -> +infinity$ эвристика (@eq-math-hybrid) сводится к точному $h_t^("CH")$) и квантиль $hat(q)_(1 - alpha)$ уровня $ceil((n_("cal") + 1)(1 - alpha)) / n_("cal")$ при обмениваемости #src("romano2019", "angelopoulos2023") дают гарантию (@eq-math-conformal) для порога $epsilon >= 0$ и риска $alpha in (0, 1)$:

$
  PP { op("rel_err")(hat(p)_("test")) <= epsilon } >= 1 - alpha.
$ <eq-math-conformal>

== Методика оценки полученных результатов

Воспроизводимый протокол оценки защищён от погрешности среды #src("mytkowicz2009") и включает четыре уровня (таблица @tab-eval-metrics):

+ Сертификат verify\_route и сверка с TD-Dijkstra: проверка связности дуг и пересчёт TTF ($epsilon_("num") = 10^(-6)$ мс); 0~% ошибки в 7-м семестре, покрытие $hat(P)_epsilon >= 1 - alpha$ в 8-м.
+ Машинно-независимые счётчики #src("goldberg2005", "mytkowicz2009"): settled\_nodes, relaxed\_arcs, ttf\_evals и кратность сокращения к TD-Dijkstra.
+ Временные и ресурсные метрики: квантили p50, p95, p99 и среднее (мс), предобработка (с), память индекса (МБ, Б/верш.).
+ Стратификация по рангам Дейкстры #src("bast2016") $2^(10) dots 2^(17)$ на срезах 03:00, 08:30, 14:00, 18:30 с фиксацией манифеста (git SHA, Rust, CPU/ОС, SHA-256, seed).

#[
  #set text(size: 10pt, hyphenate: true)
  #gost-table(
    columns: (1.15fr, 1.3fr, 1.2fr, 1.0fr),
    align: (left, left, left, left),
    caption: [Система показателей методики оценки алгоритмов маршрутизации],
    label-name: "tab-eval-metrics",
    header: (
      [Показатель],
      [Определение / единица],
      [Назначение],
      [Критерий приёмки],
    ),
    [Сертификат verify\_route],
    [Связность дуг и пересчёт TTF ($10^(-6)$ мс)],
    [Независимая проверка маршрута],
    [100~% проверок],
    [Ошибка $op("rel_err")$],
    [$frac(op("dur")(hat(p)) - op("dur")(p^*), op("dur")(p^*))$, %],
    [Контроль точности и покрытия $1 - alpha$],
    [0~% (7 сем.); $hat(P)_epsilon >= 1 - alpha$],
    [Счётчики операций],
    [settled\_nodes, relaxed\_arcs, ttf\_evals, шт.],
    [Машинно-независимое сжатие поиска],
    [Снижение к TD-Dijkstra],
    [Время запроса],
    [p50, p95, p99, среднее по рангам и 4 срезам, мс],
    [Медиана, хвост и ускорение],
    [Ускорение на всех срезах],
    [Предобработка и память],
    [Сборка индекса (с); ОЗУ (МБ, #box[Б/верш.])],
    [Цена индекса на Парето-фронте],
    [В пределах ОЗУ станции],
  )
]
