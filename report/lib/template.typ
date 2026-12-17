#let line-gap = 0.725em
#let body-size = 14pt

#let report(body) = {
  set document(title: "Отчёт по НИР", author: "Мичков Е.В.")
  set page(
    paper: "a4",
    margin: (left: 30mm, right: 15mm, top: 20mm, bottom: 20mm),
    numbering: none,
  )
  set text(
    font: "Times New Roman",
    size: body-size,
    lang: "ru",
    fill: black,
    overhang: false,
    top-edge: 1em,
    bottom-edge: 0em,
  )
  set par(
    first-line-indent: (amount: 1.25cm, all: true),
    justify: true,
    leading: line-gap,
    spacing: line-gap,
  )
  show math.equation: set text(font: (
    "STIX Two Math",
    "New Computer Modern Math",
  ))
  set math.equation(numbering: "(1)", supplement: none)
  show math.equation.where(block: true): set block(above: 1.8em, below: 1.8em)

  set list(marker: [--], indent: 1.25cm, spacing: line-gap)
  set enum(numbering: "1)", indent: 1.25cm, spacing: line-gap)

  set heading(numbering: "1.1")
  show heading: it => {
    set text(size: body-size, weight: "bold", hyphenate: false)
    set par(justify: false, first-line-indent: 0pt)
    if it.level == 1 { pagebreak(weak: true) }
    if it.numbering == none {
      block(below: 1.2em, width: 100%, align(center, upper(it.body)))
    } else {
      block(
        above: 1.6em,
        below: 1.2em,
        pad(left: 1.25cm, [#counter(heading).display(it.numbering) #it.body]),
      )
    }
  }

  show figure.where(kind: image): set figure(supplement: "Рисунок")
  show figure.where(kind: table): set figure(supplement: "Таблица")
  show figure.where(kind: table): set figure.caption(position: top)
  show figure.where(kind: table): set block(breakable: true)
  set figure.caption(separator: [ – ])
  show figure.caption: set text(hyphenate: false)
  show figure.caption: set par(
    leading: 0.15em,
    justify: false,
    first-line-indent: 0pt,
  )
  show figure.caption.where(position: top): set align(left)
  show figure: set block(above: 1.4em, below: 1.4em)
  show table: set par(leading: 0.3em, justify: false, first-line-indent: 0pt)

  show ref: it => {
    let target = it.element
    if target != none and target.func() == figure {
      link(target.location(), numbering(target.numbering, ..target.counter.at(
        target.location(),
      )))
    } else {
      it
    }
  }
  show outline.entry: set text(weight: "regular")
  body
}

#let section(title) = heading(level: 1, numbering: none, title)

#let gost-table(
  columns: auto,
  align: auto,
  caption: none,
  label-name: none,
  header: (),
  ..cells,
) = {
  let continuation = context {
    let target = query(selector(label(label-name))).first()
    let first = target.location().page()
    if here().page() != first {
      let num = numbering(
        target.numbering,
        ..target.counter.at(target.location()),
      )
      pad(bottom: 6pt, std.align(
        left,
      )[Продолжение таблицы #num])
    }
  }
  let column-count = if type(columns) == array { columns.len() } else {
    columns
  }
  [#figure(
      caption: caption,
      table(
        columns: columns,
        align: align,
        table.header(
          table.cell(
            colspan: column-count,
            stroke: none,
            inset: 0pt,
            continuation,
          ),
          ..header,
        ),
        ..cells,
      ),
    ) #label(label-name)]
}

#let title-page(
  group: "",
  topic: "",
  semester: "",
  year: "",
  student: "",
  supervisor: "",
  city-year: "",
) = {
  set page(
    margin: (left: 20mm, right: 10mm, top: 14mm, bottom: 14mm),
    numbering: none,
  )
  set par(
    first-line-indent: 0pt,
    justify: false,
    leading: 0.45em,
    spacing: 0.45em,
  )
  align(center)[
    #text(
      size: 9pt,
    )[МИНИСТЕРСТВО НАУКИ И ВЫСШЕГО ОБРАЗОВАНИЯ РОССИЙСКОЙ ФЕДЕРАЦИИ]
    #v(0.5em)
    #text(
      size: 7pt,
      weight: "bold",
    )[ФЕДЕРАЛЬНОЕ ГОСУДАРСТВЕННОЕ АВТОНОМНОЕ ОБРАЗОВАТЕЛЬНОЕ УЧРЕЖДЕНИЕ ВЫСШЕГО ОБРАЗОВАНИЯ]
    #v(0.2em)
    #text(
      size: 9pt,
      weight: "bold",
    )[«НАЦИОНАЛЬНЫЙ ИССЛЕДОВАТЕЛЬСКИЙ ТЕХНОЛОГИЧЕСКИЙ УНИВЕРСИТЕТ ]#text(
      size: 12pt,
      weight: "bold",
    )[«МИСИС»]
  ]
  v(1.2em)
  [
    Институт ИТКН \
    Кафедра инженерной кибернетики \
    #text(
      weight: "bold",
    )[Направление подготовки: 01.03.04 прикладная математика] \
    #text(weight: "bold")[Квалификация (степень): бакалавр] \
    #text(weight: "bold")[Группа:] #group
  ]
  v(2.5em)
  align(center)[
    #text(size: 28pt, weight: "bold")[ОТЧЕТ]
    #v(0.3em)
    #text(size: 18pt, weight: "bold")[ПО НАУЧНО-ИССЛЕДОВАТЕЛЬСКОЙ РАБОТЕ]
    #v(1em)
    на тему: #text(weight: "bold")[«#topic»]
    #v(1em)
    #text(size: 16pt, weight: "bold")[#semester]
    #v(0.4em)
    #year уч. год.
  ]
  v(2.5em)
  let signature(role, hint-right, name) = grid(
    columns: (5.8cm, 3.6cm, 1fr),
    column-gutter: 6pt,
    row-gutter: 2pt,
    text(weight: "bold", role),
    align(center)[#box(width: 3.1cm, repeat[\_]) /],
    align(center)[#name /],

    [],
    align(center, text(size: 8pt)[подпись]),
    align(center, text(size: 8pt, hint-right)),
  )
  signature([Студент], [Фамилия И.О.], student)
  v(1em)
  signature([Руководитель НИР], [должность, уч. степ. Фамилия И.О.], supervisor)
  v(2em)
  text(weight: "bold")[Оценка: #box(width: 9.5cm, repeat[\_])]
  v(0.8em)
  text(weight: "bold")[Дата защиты: #box(width: 8.2cm, repeat[\_])]
  v(2em)
  text(size: 15pt, weight: "bold")[Утвердил:]
  v(0.5em)
  signature(
    [Председатель комиссии],
    [Фамилия И.О.],
    [#box(width: 6.2cm, repeat[\_])],
  )
  v(1fr)
  align(center, text(weight: "bold")[Москва #city-year])
  pagebreak()
}

#let start-numbering() = {
  set page(numbering: "1", number-align: center)
}

#let appendix(letter, title, body) = {
  pagebreak(weak: true)
  counter(figure.where(kind: table)).update(0)
  counter(figure.where(kind: image)).update(0)
  set figure(numbering: n => letter + "." + str(n))
  {
    show heading.where(level: 1): _ => {
      set text(size: body-size, weight: "bold", hyphenate: false)
      set par(justify: false, first-line-indent: 0pt, leading: 0.45em)
      block(below: 1.2em, width: 100%, align(center)[
        ПРИЛОЖЕНИЕ #letter \
        #v(0.35em)
        #title
      ])
    }
    heading(level: 1, numbering: none)[Приложение #letter #title]
  }
  body
}
