$ErrorActionPreference = 'Stop'

& cargo build --manifest-path (Join-Path $PSScriptRoot 'Cargo.toml') --locked --release --target wasm32-unknown-unknown
if ($LASTEXITCODE -ne 0) { throw 'WASM build failed.' }

Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'target/wasm32-unknown-unknown/release/pdf_page_count.wasm') -Destination (Join-Path $PSScriptRoot 'pdf-page-count.wasm')
