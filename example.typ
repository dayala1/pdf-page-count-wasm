#import "lib.typ": pdf-page-count, include-pdf

#let data = read("tests/real.pdf", encoding: none)

El PDF tiene #pdf-page-count(data) páginas.

#include-pdf(data, height: 1fr)
