# 0013. PDFs are read for their text layer with pdf-extract

Status: accepted

## Context

Most documents people want to ask about are PDFs. Without them, Lumen only serves teams whose docs are already Markdown or code. The plan ruled out a document-parsing platform (layout analysis, tables, OCR) because it does not fit a 6 GB laptop. Reading the text layer of a born-digital PDF is a much smaller job.

## Options

- **pdf-extract** (MIT, pure Rust, on lopdf): returns the text of every page from bytes in memory. No native libraries and no build-time code generation in its own crates.
- **pdfium bindings**: better layout, but a native library has to be shipped per platform.
- **Shelling out to `pdftotext`**: good output, but a system dependency the lite profile cannot assume.

## Decision

- Use `pdf-extract` 0.12 in `lumen-ingest`. A PDF becomes a `Text` document. Line ends are kept, runs of blank lines and page breaks collapse into one paragraph break, and the stored text is what spans point into.
- Parsing runs inside `catch_unwind`, and on a blocking thread for uploads. A malformed file is skipped with its reason; it never stalls the job.
- PDFs may be up to 32 MB, against 1 MB for text files, in folder ingest and in uploads. The upload route allows 48 MB request bodies; other routes keep 8 MB.
- Uploads carry text files as `text` and PDFs as `base64` in the same JSON request.
- Before adding the crate, its repository and the sources of the PDF-specific crates it pulls in (lopdf, adobe-cmap-parser, cff-parser, postscript, type1-encoding-parser, pom, rangemap) were scanned with SkillSpector. The findings were a changelog line, a code comment and licence text, so none were real, and none of these crates starts processes or opens network connections.

## Consequences

- Scanned PDFs without a text layer are rejected with a message that says OCR is needed. OCR stays out of scope.
- Multi-column layouts and tables come out in reading order as pdf-extract sees them, so a sentence may occasionally be split across columns. Citations still point at real offsets in the extracted text, so evidence stays checkable.
- About 30 new crates enter the build, most of them small (RustCrypto primitives for encrypted PDFs, flate2, nom). The release binary grows accordingly.
