# Colouring queries from GPUI Component

The `.scm` files here are tree-sitter highlight and injection queries copied
unchanged from GPUI Component 0.11.0
(<https://github.com/longbridge/gpui-kit>,
`crates/ui/src/highlighter/languages/`, as vendored in
`app/vendor/gpui-component/src/highlighter/languages/`), so Sandhill Next
colours Markdown, HTML, JavaScript and JSON as today's app does. GPUI
Component is under the Apache License 2.0 (`LICENSE-APACHE`, copied beside
them); the Markdown queries say they come from nvim-treesitter, also under
Apache-2.0. `app-next/make-app.sh` ships that licence in the app's notices.

| File | From |
|---|---|
| `markdown-highlights.scm`, `markdown-injections.scm` | `languages/markdown/` |
| `markdown_inline-highlights.scm` | `languages/markdown_inline/` |
| `html-highlights.scm`, `html-injections.scm` | `languages/html/` |
| `javascript-highlights.scm`, `javascript-injections.scm` | `languages/javascript/` |
| `json-highlights.scm` | `languages/json/` |

The other languages use their grammar crates' own queries; R and Python
put Sandhill's patterns first (`../colour.rs`).
