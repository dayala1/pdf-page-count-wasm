#let engine = plugin("pdf-page-count.wasm")

// Pass PDF bytes, or use read("file.pdf", encoding: none) at the call site.
#let pdf-page-count(data) = int(str(engine.page_count(data)))

// Start each imported page on a new Typst page, retaining the current page style.
#let include-pdf(data, pages: none, width: 100%, height: auto, wrapper: it => it, ..args) = {
  let n = pdf-page-count(data)
  if pages == none { pages = range(n) }
  for i in pages {
    if i > 0 { pagebreak() }
    wrapper(image(data, page: i + 1, width: width, height: height, ..args))
  }
}
