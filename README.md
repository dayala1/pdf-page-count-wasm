# PDF page count para Typst

Plugin WebAssembly para obtener el número de páginas del PDF original sin renderizarlo. Lee las referencias cruzadas y el catálogo, resuelve el nodo raíz del árbol de páginas y devuelve su atributo `/Count` como entero ASCII. La función `image` de Typst sigue encargándose de la inclusión de cada página.

## Uso

Copia `pdf-page-count.wasm` y `lib.typ` en tu proyecto Typst (en el mismo directorio entre sí). En la plantilla o documento añade:

```typst
#import "lib.typ": pdf-page-count, include-pdf

#let pdf = read("documento.pdf", encoding: none)
#pdf-page-count(pdf)

#include-pdf(pdf, width: 100%)
```

La función recibe los bytes para evitar problemas de rutas relativas al archivo que define `lib.typ`. El PDF se lee desde el archivo Typst que hace la llamada. `include-pdf` comienza en la posición actual y añade saltos de página entre las páginas importadas; conserva márgenes, encabezados, pies y tamaño de página del documento Typst. Para empezar en una página nueva, usa `#pagebreak()` antes. Puedes pasar otros parámetros de `image`, salvo `page` (gestionado automáticamente). Por ejemplo `height: 80%` para ajustar documentos con una relación de aspecto distinta. No preserva automáticamente el tamaño y orientación originales.

También se puede usar el WASM directamente, sin `lib.typ`:

```typst
#let p = plugin("pdf-page-count.wasm")
#let pdf-page-count(data) = int(str(p.page_count(data)))
#pdf-page-count(read("documento.pdf", encoding: none))
```

## Código fuente y compilación

Necesitas Rust y el target wasm32-unknown-unknown:

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --release --target wasm32-unknown-unknown
```

El binario resultante es `target/wasm32-unknown-unknown/release/pdf_page_count.wasm`; cópialo como `pdf-page-count.wasm` al lado de `lib.typ`. `Cargo.lock` contiene las versiones probadas. No se necesita Rust ni Python para usar el WASM ya compilado en Typst.

## Pruebas

En la raíz del proyecto (Typst 0.15.1, Rust 1.95.0):

```sh
python tests/generate.py
typst compile tests/real.typ tests/real.pdf
typst compile --root . tests/check.typ tests/check.pdf
typst compile example.typ example.pdf
```

Los seis recuentos se comprueban con `assert.eq` durante la compilación, incluidos PDF con xref tradicional, xref stream y objetos comprimidos, predictor PNG, revisión incremental y PDF creado por Typst. También se prueba la inclusión de tres páginas mediante `image`.

## Alcance y limitaciones

- Soporta PDF no cifrados con referencias cruzadas tradicionales, xref streams, formatos híbridos y revisiones incrementales; puede resolver objetos comprimidos con FlateDecode, incluidos predictores PNG y TIFF de 8 bits.
- No reconstruye árboles de páginas dañados ni valida físicamente cada hoja: confía en el `/Count` del árbol de páginas, como debe hacer un PDF válido. No necesita descomprimir las imágenes ni los contenidos gráficos.
- No admite PDF cifrados ni filtros estructurales distintos de FlateDecode (o streams sin filtro), ni predictores distintos de los descritos; el límite de descompresión por stream estructural es 64 MiB. Si no puede interpretar la estructura, genera un error de compilación en lugar de devolver un resultado aproximado.
- No es un lector PDF completo. Se ha probado con los seis casos descritos, pero no con todas las variantes posibles del formato. El código usa un parser propio porque no fue posible descargar lopdf; usa flate2 y wasm-minimal-protocol, disponibles localmente.
- El recuento no equivale a incrustar las páginas como páginas PDF originales con sus anotaciones y estructura; la inclusión utiliza el mecanismo de imagen nativo de Typst (PDF como imagen desde Typst 0.14).
