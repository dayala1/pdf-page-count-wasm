#import "../lib.typ": pdf-page-count, include-pdf
#for (name, count) in (("one",1),("classic",4),("compressed",7),("predictor",9),("incremental",5),("real",3)) {
  let actual = pdf-page-count(read(name + ".pdf", encoding: none))
  assert.eq(actual, count)
  [#name: #actual pages (OK) \ ]
}
#pagebreak()
#include-pdf(read("real.pdf", encoding: none), width: 80%, height: 80%)
