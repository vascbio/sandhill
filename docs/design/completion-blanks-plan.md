# Plan: completion blanks (templates and required arguments you Tab through)

Status: written on 2026-12-04 and approved by Juanjose the same day
(Q602), with Q603 A (only what R really needs) and Q604 A (Tab goes to
the next blank). The decision is in `docs/decisions/editor-and-kernels.md`.
Phase 1 (templates) was built on 2026-12-04. Where it differs from what
follows:
- nsh 0.8.1 had one more gap than section 2 lists: text typed at a
  blank's end fell outside the blank, so a third letter ended the walk.
  The blank Tab is on now grows with what is typed at either edge.
- Section 10's "editor setting" for the walk's keys is a context the app
  gives the editors (`EditorSnippetKeys`). While a walk lasts, the editor
  binds Tab, Shift+Tab and Escape over every other binding of those keys
  and hands them to Sandhill (`app/src/editor/language/blanks.rs`).
- Return in scripts, cells and chunks needed no change: the list's
  Return accepts and the walk goes on, and a new line typed in a blank
  stays in it. Only the Console's Return, ⌘↵ and ⇧↵ check for untouched
  blanks.
- A template's documentation is made in `items.rs`, not `popups.rs`.
- Section 5's order was not enough. Ark 0.1.252 sorts every package
  (`3-1-forcats`) and function (`4-1-format`) ahead of its keywords and
  templates (`4-for`), so with real packages installed `for` came last of
  about a hundred names. A template named exactly what was typed now
  goes to the top, its keyword next; anything typed shorter keeps Ark's
  order, the template still before its keyword.
- The walk's Escape takes over the editor's own, which turns a
  selection into a caret. On screen, Escape on `condition` left it
  selected and ⌘↵ then ran just `condition`. The walk's Escape now does
  that too: the selected blank becomes a caret at its end.

On 2026-12-04 Juanjose asked for code completion that fills in templates
and a function's required arguments as **blanks**. A blank is a word
written for you and selected, so typing replaces it. Accepting a
suggestion selects its first blank. Tab jumps to the next blank, Shift+Tab
goes back, and Escape stops. He picked:

- "Tab through R's templates", from the page on nsh 0.8's new features.
  This uses nsh's snippet completions with placeholders
  ([nsh #3790](https://github.com/longbridge/nsh/pull/3790)).
- "B. Required arguments as blanks", for functions, over the recommended
  "keep it as now". For example, `DESeqDataSetFromMatrix` becomes
  `DESeqDataSetFromMatrix(countData, colData, design)`, with each name a
  blank. Sandhill reads the arguments from the function itself.

This replaces part of the completion decision of 2026-11-13. It also adds
exceptions, while blanks are being filled, to three settled rules: Tab
opening the list (2026-11-13), Escape doing nothing else once it closes
the hint (2026-11-26), and Enter running finished code in the Console
(2026-12-03). See "Decision to record once approved" at the end.

Words used here:
- A **walk** is the time during which Tab moves between the blanks of one
  accepted suggestion.
- A **template** is a suggestion that writes a whole construct, such as
  `for (variable in vector) { }`.
- An **untouched** blank is one nobody has typed into yet.

## 1. How it works today

- **Plain text.** `app/src/editor/language/items.rs`, `finish`, turns every
  snippet a server sends into plain text (`snippet_text`).
  `${1:condition}` becomes `condition`, and the caret goes to `$0`, else to
  the lowest stop. Ark's tab character (`\t`) goes in as a real tab.
- **Python brackets.** A Python function, method or constructor gets `()`.
  Nothing gets `()` before an existing `(`.
- **Accepting.** `completion.rs`, `on_completion_accept`: nsh inserts the
  text with the caret at its end, and Sandhill moves the caret back into
  the brackets (`MoveLeft`, once per character). So `library` gives
  `library(|)`.
- **The signature hint** (`signature.rs`) appears after `(` or `,`.
  - It asks the language server's `textDocument/signatureHelp`: Ark for R,
    ty for Python.
  - Otherwise it asks the kernel's `inspect`: IPython's `Signature:`
    line, or R's `function (…)`.
  - It hides on any selection.
  - Escape closes it. An open list takes the first Escape.
- **The Console** (`panes/bottom/console.rs`).
  - R with Ark completes from Ark's language server, with the draft as a
    one-cell document (`.sandhill/console`).
  - Other kernels answer `complete` themselves.
  - The hint works there as in scripts.
- **Keys.**
  - `editor/keys.rs` binds Tab and Return each time an editor takes the
    keyboard. Tab (`completion::tab`) opens the list after a name, `$`,
    `(` and the like, and indents elsewhere.
  - `editor/run.rs` binds ⌘↵ and ⇧↵: run the selection, else the
    statement.
  - `console.rs` binds Return (run finished code, else add a `+` line),
    Tab, and Up and Down.
  - `signature.rs` binds Escape while the hint shows.
  - nsh binds the list's Up, Down, Return, Tab and Escape while the list
    shows.
  - In nsh-core's keymap the newest binding of a key wins. So today the
    order in which keys were bound decides what a key does.

## 2. What nsh 0.8.1 offers, and what it lacks

This was read in `app/vendor/nsh-base/src/editor/snippet.rs` and
`completion.rs`. Sandhill builds with that copy, and its snippet code is
the crates.io release's.

**What it offers:**
- An item of kind `Snippet` that the app gives to `present_completions`
  goes in as an LSP snippet when it is accepted. The item looks like
  `EditorCompletionItem { kind: Some(EditorCompletionKind::Snippet),
  insert_text, .. }`.
  - Supported: `$1`, `${1:default}`, choices, variables, `$0` and escapes.
  - Its first blank is selected.
  - While the walk is on, nsh binds Tab (next), Shift+Tab (back) and
    Escape (stop).
  - Without `$0`, there is a last stop at the text's end.
- The walk ends on Escape, on Tab after the last stop, on an edit outside
  the blanks, when the editor loses the keyboard, and when the app sets the
  text.
- From Rust, that is all there is. `EditorApi` has no call to insert a
  snippet, read the walk, step it or end it.

**Gaps that matter here:**
1. **Accepting any suggestion ends the walk.** `accept_completion` calls
   `end_snippet` first. Typing in a blank opens the list:
   - a letter right after `(` or `,` opens it at once;
   - so does the third letter of a word.

   The list's Tab is bound later, so it wins and accepts the top
   suggestion. So "type `gene`, press Tab, go to the next blank" fails as
   nsh ships: Tab takes the top suggestion and ends the walk.
2. **Only kind `Snippet` gets blanks.** Sandhill's badge hook
   (`EditorCompletionLook::kind`) sees only the kind. A function sent as a
   snippet would therefore show the `s` badge instead of `f`.
3. **Waiting blanks aren't drawn.** Nothing marks the blanks still
   waiting; only the current one is selected.
4. **Text goes in as sent.** New lines get no indent, and tabs stay tabs.
5. **The walk lingers.**
   - After the last stop, the walk stays on until one more Tab, which then
     does nothing else.
   - The walk also survives the caret moving elsewhere. A later Tab far
     away jumps back to the blanks.

## 3. What Ark sends (Ark 0.1.252)

**Which Ark:**
- On this Mac, Sandhill uses the registered Ark kernel, version 0.1.252.
  The version was read from the program's text; the program was not run.
- The Linux package pins 0.1.252 (`packaging/linux/build-deb.sh`).
- For servers, the Mac app carries the newest Ark release at the time the
  app is built (`.github/workflows/mac-app.yml`, `app/bundle-mac.sh`).
  That copy is not pinned, so a later Ark could change what follows. A
  test guards against that (section 12).

**Templates** come from
[`keyword.rs`](https://github.com/posit-dev/ark/blob/0.1.252/crates/ark/src/lsp/completions/sources/composite/keyword.rs):

| Label | Snippet |
| --- | --- |
| `if` | `if (${1:condition}) {\n\t${0}\n}` |
| `else` | `else {\n\t${0}\n}` |
| `repeat` | `repeat {\n\t${0}\n}` |
| `while` | `while (${1:condition}) {\n\t${0}\n}` |
| `fun` | `${1:name} <- function(${2:variables}) {\n\t${0}\n}` |
| `for` | `for (${1:variable} in ${2:vector}) {\n\t${0}\n}` |

- Each template has kind `Snippet` and the snippet format. Its
  documentation is the snippet itself, in an R code block.
- The bare keywords (`if`, `else`, `repeat`, `while`, `function`, `for`,
  and others) come too, as kind `Keyword`, ahead of the templates.

**Roxygen tags** come from
[`comment.rs`](https://github.com/posit-dev/ark/blob/0.1.252/crates/ark/src/lsp/completions/sources/unique/comment.rs).
- They are offered in a comment whose word starts with `@`. They are the
  tags of the installed roxygen2 package (`roxygen2-tags.yml`), labelled
  by the tag's name.
- A tag with a template is a snippet, such as
  `param ${1:name} ${2:description}`. Its new lines are continued with
  `#' `.
- The items have no kind.
- Sandhill's trigger rule never asks for completions in a comment. So
  today they show only when Tab is pressed after `@`.

**Functions** come from
[`completion_item.rs`](https://github.com/posit-dev/ark/blob/0.1.252/crates/ark/src/lsp/completions/completion_item.rs)
and
[`function_context.rs`](https://github.com/posit-dev/ark/blob/0.1.252/crates/ark/src/lsp/completions/function_context.rs).
- Kind `Function`, with `name($0)` as a snippet and a command that asks for
  the signature hint.
- Just the name inside `args()`, `debug()`, `debugonce()`, `formals()`,
  `help()`, `trace()`, `str()` and after `?`.
- `name(` over brackets that are already there.
- No arguments.

**Arguments** come as `name = `, kind `Field`. `...` inserts nothing, and
Sandhill drops it.

**Resolving** a function item
([`resolve.rs`](https://github.com/posit-dev/ark/blob/0.1.252/crates/ark/src/lsp/completions/resolve.rs))
adds its help page only. There are no arguments there either.

## 4. The design: two paths

**1. Templates and roxygen tags go to nsh as snippets**, with their blanks.
- Items whose only stop is the end keep today's path: plain text, with the
  caret put in place. These are `else`, `repeat` and Ark's `name($0)`.
  Otherwise `library(` would start a walk with a single stop, and Tab
  would end it instead of opening the package list.

**2. Functions are accepted as today:** `name()` with the caret inside, at
once. **Then Sandhill writes the blanks.**
- It replaces `()` with, for example, `(countData, colData, design)`.
  It does this through a new editor call (section 10).
- It only does so if the arguments are known within the time limit and
  nothing was typed or moved since.
- Reading arguments never slows the list.
- A function item keeps kind `Function`, so its badge stays `f`.
- The blanks are a second undo step. ⌘Z once takes them away and leaves
  `name()`.

## 5. Templates and roxygen tags (Phase 1)

- **The tab character.** Every `\t` at a line's start becomes one indent
  step of the file's language (R: two spaces). Every line after the first
  gets the caret line's own indent. `for` typed at an indent of two gives:

  ```r
    for (variable in vector) {
      
    }
  ```

- **The order in the list.** A template comes before the bare keyword of
  the same name, so `for` and Return give the loop.
- **Documentation.** The panel beside the list shows the template as it
  will be written, with blanks as their names. It does not show Ark's
  snippet syntax.
- **Roxygen tags.**
  - A tag with a template becomes a snippet: kind `Snippet`, badge `s`.
    `#' @param name description` walks `name`, then `description`.
  - `@` in a `#'` line opens the list of tags, as `$` does in code (today
    only Tab does). Other comments stay quiet.
- **A walk through `for`:**
  - `variable` is selected.
  - Type `gene` and press Tab: `vector` is selected.
  - Type `rownames(res)` and press Tab: the caret goes to the empty line
    inside the braces, and the walk is over.

## 6. Required arguments in R (Phase 2)

### Where they come from

They come from the running R session, through a new daemon call,
`call_arguments`. It is a quiet snippet like `help_page`'s: no history and
no run. It reads `formals()` and the function's own code.

Ark's signature (the one the hint shows) is not enough on its own. It shows
which arguments lack a default, not which are optional in practice.

Checked in DESeq2's source:
- `results()` has seven arguments with no default: `object`, `contrast`,
  `name`, `cooksCutoff`, `filter`, `theta` and `filterFun`. Its code tests
  all but `object` with `missing()`
  ([R/results.R](https://github.com/thelovelab/DESeq2/blob/devel/R/results.R)).
- `DESeq()` tests its three (`betaPrior`, `reduced`, `modelMatrixType`) the
  same way.

So the hint keeps Ark's signature, and the blanks come from the session.

How the function is found, as written:
- a name on the search path (`get0`);
- or `pkg::name` and `pkg:::name`, only if that package is already loaded.

The reader never loads a package and never calls the function.

### Which arguments become blanks (Q603 asks how strict)

An argument becomes a blank when all of these hold:
1. **It has no default.** Read with `formals(args(f))`, so primitives such
   as `length` and `log` work too.
2. **It is not `...`.**
3. **Its code never treats it as optional.** That is, the code never tests
   it with `missing()` (DESeq2's `results` and `DESeq`; base `library` and
   `sample`).
   - A test that only stops with an error still counts as required. For
     example, `if (missing(design)) stop("design is missing")` in DESeq2's
     `DESeqDataSetFromHTSeqCount`.
4. **The function is not a generic.** If it is, only some arguments count:
   - An S3 generic (its code calls `UseMethod`) gives its first argument,
     plus any other that its `default` method also needs. `plot` gives
     `plot(x)`, because `plot.default` has `y = NULL`. `merge` gives
     `merge(x, y)`.
   - An S4 generic gives only its first argument, as in `counts(object)`
     and `assay(x)`.
5. **The function doesn't pass on optional arguments by reading its own
   call** with `match.call()`. If it does, only its first argument counts:
   `lm(formula)`, `glm(formula)`.

**Examples.** These were read from the functions' code (DESeq2's on GitHub,
`devel`). The tests confirm them on real R where the package is installed.

| You accept | You get |
| --- | --- |
| `DESeqDataSetFromMatrix` | `DESeqDataSetFromMatrix(countData, colData, design)` |
| `DESeqDataSetFromHTSeqCount` | `DESeqDataSetFromHTSeqCount(sampleTable, design = design)` |
| `results` | `results(object)` |
| `DESeq` | `DESeq(object)` |
| `plot` | `plot(x)` |
| `lm` | `lm(formula)` |
| `vapply` | `vapply(X, FUN, FUN.VALUE)` |
| `library` | `library()`, as today, and the package list opens |
| `c`, `paste`, `sum` | `c()` and so on, as today |

**The strict rule.** Q603's other answer uses rules 1 and 2 only:
- `results()`, with no blanks: seven of its arguments have no default,
  more than the cap of six (section 8), so none are written and the hint
  lists them.
- `DESeq(object, betaPrior = betaPrior, reduced = reduced,
  modelMatrixType = modelMatrixType)`
- `plot(x, y)`
- `lm(formula, data, subset, weights, na.action, offset = offset)`, at the
  cap.

### When R can't answer

- **R is busy running code.** `DESeq()` can take minutes.
  - Functions read earlier get blanks. The session's answers are kept
    until a run ends, the session restarts or the Console moves to another
    session.
  - Other functions get today's `()` and the hint.
- **The package isn't loaded yet** (`library(DESeq2)` written but not
  run): today's `()`. Once `library(DESeq2)` runs, blanks come.
- **Not a function, or not found:** today's `()`.

## 7. Required arguments in Python (Phase 3)

**Where they come from:**
- The kernel, through the same call: `inspect.signature` of the object
  found as written (`sc.pp.neighbors`, `adata.obs.groupby`).
  - It never imports or calls anything.
  - A property along the way is read, as IPython's own `inspect` does.
- Sometimes the kernel can't answer: it is busy, or the name isn't defined
  yet (an `import scanpy as sc` not yet run). Then ty's signature is used.
  The hint asks for it anyway right after the `(`, so this is one request,
  not two.
- The kernel is preferred when both answer, because it sees through
  decorators that keep the signature (scanpy's functions carry several).
- A signature of only `*args` and `**kwargs` usually means a wrapper hides
  the real one. It counts as no answer, and ty's signature is used.

**Rules:**
- A positional argument with no default becomes a blank. That includes
  positional-only ones, as in `len(obj)`.
- A keyword-only argument with no default is written `name=`, with its
  blank after it. Without the name the call fails.
- `*args` and `**kwargs` never become blanks.
- `self` and `cls` are left out for a method called on an object.
  `inspect.signature` of a bound method already leaves them out. Through
  the class, `self` is a real argument.
- **Overloads:** only what every form requires.
  - pandas' `read_csv` has four overloads. Two of them require `iterator=`
    or `chunksize=`.
  - Only `filepath_or_buffer` is required by all of them
    ([readers.py](https://github.com/pandas-dev/pandas/blob/main/pandas/io/parsers/readers.py)).
- A built-in whose signature Python can't read gets `()`, as today.

**Examples.** These were read from the source on GitHub. The tests confirm
them where the packages are installed.

| You accept | You get |
| --- | --- |
| `sc.pp.neighbors` | `sc.pp.neighbors(adata)` |
| `sc.tl.rank_genes_groups` | `sc.tl.rank_genes_groups(adata, groupby)` |
| `pd.read_csv` | `pd.read_csv(filepath_or_buffer)` |
| `adata.obs.groupby` | `adata.obs.groupby()`, as today |

## 8. Writing the blanks (both languages)

- **Names as blanks.** This follows Juanjose's example: `countData`, not
  `countData = `. A filled call reads
  `DESeqDataSetFromMatrix(cts, coldata, ~ dex)`.
- **`name = ` only where position would be wrong:**
  - an argument after one that was left out:
    `DESeqDataSetFromHTSeqCount(sampleTable, design = design)`, because
    `directory` sits between them;
  - an argument after `...` in R;
  - a keyword-only argument in Python.

  Only the value is the blank.
- **A pipe.** Right after `|>` or `%>%`, the first blank is left out. That
  includes a pipe at the end of the line before. Examples: `res |> head()`
  and `cts |> DESeqDataSetFromMatrix(colData, design)`.
- **Brackets already typed.** If they are already there, empty or not, no
  blanks are written. Ark's `name(` over existing brackets works as today.
- **A function passed, not called.**
  - Inside Ark's `args()`, `debug()` and the others, the name alone, as
    today.
  - Also when the hint shows that the argument being typed takes a
    function: `FUN`, `f`, `.f`, `fun`, `func`, `function`, `key` or `what`.
    Then the name goes in alone, with no brackets: `lapply(genes, nchar)`,
    `sorted(genes, key=len)`. Today these get `()` by mistake.
- **No required arguments:** `()` with the caret inside, as today. There is
  no walk, so Tab still opens the list.
- **Many required arguments:** up to six become blanks. Above six, none are
  written; the hint lists them. Few real functions get there once the
  rules above have run.
- **The last Tab** puts the caret after the closing bracket, and the walk
  ends.
- **Undo.** ⌘Z once takes the blanks away and leaves `name()`.

## 9. Keys

**One rule for all keys.** Sandhill's own handlers ask the editor, at the
moment the key is pressed, whether a walk is on and whether the list
shows. They don't rely on which binding is newest. This uses the editor
calls from section 10.

**The changes:**
- Sandhill's copy of nsh leaves the walk's Tab, Shift+Tab and Escape to
  Sandhill.
- Its list leaves Tab to the walk while one is on (if Q604 keeps the
  recommended answer).
- `app/src/editor/keys.rs`, `app/src/panes/bottom/console.rs`,
  `app/src/editor/run.rs`, `app/src/cells.rs` and
  `app/src/editor/language/signature.rs` gain the checks below.

| Key | During a walk | Outside a walk (unchanged) |
| --- | --- | --- |
| Tab | Next blank. If the list shows, it closes and what you typed stays (Q604). After the last blank, the caret goes after the closing bracket (or to `$0`) and the walk ends. | Opens the list after a name, `$`, `(` and the like; else indents. The list's Tab accepts. |
| Shift+Tab | Previous blank (selected again) | Outdents |
| Escape | If the list shows, it closes and the walk goes on. Otherwise the walk stops and the hint closes too, in one press. The blanks stay as written. | The list first, then the hint (2026-11-26) |
| Return in a script, cell or chunk | If the list shows, it accepts, and the walk goes on. Otherwise it types a new line (over the selected blank, as typing does). | As today |
| Return in the Console | If the list shows, it accepts. With an untouched blank, it **doesn't run**: it selects the first untouched blank. Otherwise it runs, or adds a `+` line, as today, and the walk ends. | As today |
| ⌘↵ and ⇧↵ in a script | With an untouched blank, nothing runs: the first one is selected. Otherwise it runs the whole statement around the caret, never just the selected blank, and the walk ends. | Runs the selection, else the statement |
| Shift+Enter in a cell or chunk | Like ⌘↵: with an untouched blank, it selects it and doesn't run. | Runs the cell |
| Typing | Replaces the selected blank; the walk goes on | As today |
| A click or arrow keys out of the inserted text | The walk ends (as VS Code does) | |

**Why untouched blanks never run.** In Bioconductor code a left-over blank
name is often a real function: `colData`, `design` and `counts` are all
accessors. A run with `DESeqDataSetFromMatrix(cts, colData, design)` would
pass functions instead of failing clearly. To keep a name as written,
press Escape first. Once the walk ends, a run runs what is there.

**In the Console:**
- Up and Down still recall history. A recalled command replaces the draft,
  which ends the walk.
- A template body is "finished" code once its `}` is there, so Return runs
  it. Shift+Return adds lines inside it, as now.

## 10. Changes to Sandhill's copy of nsh (`app/vendor/nsh-base`)

Each change is recorded in its `SANDHILL.md`, carried over by hand at each
nsh update, and to be offered to nsh. They live in `src/editor/completion.rs`
and `src/editor/mod.rs`.

1. **Blanks the app can drive** (Phase 1).
   - New `EditorApi` calls:
     - insert a snippet over a range, and walk it;
     - read the walk: its blanks' places, the current one, and which were
       typed into (`snippet_tracked`);
     - step it (Tab and Shift+Tab);
     - end it.
   - New editor setting: a walk's keys (Tab, Shift+Tab, Escape) are left
     to the app.
   - While a walk is on, the list leaves Tab to the app.
2. **The walk survives a suggestion accepted inside a blank** (Phase 1).
   - A plain suggestion moves the blanks with the edit. Today
     `inserting` makes `snippet_edited` skip them, and `accept_completion`
     ends the walk.
   - A suggestion with blanks of its own is walked first. Then the outer
     ones resume. VS Code does this too.
3. **The walk ends sooner** (Phase 1):
   - when it reaches its last stop, so the next Tab is a normal Tab;
   - when the caret leaves the text the walk covers.

The waiting blanks are drawn by Sandhill through the editor's existing
`decorations`, from the places that change 1 reports. That needs no nsh
change.

## 11. The signature hint and the look

**The hint during a walk:**
- A selected blank keeps the hint up. The hint is asked for at the blank's
  start, with that blank's argument in bold. Today any selection hides it.
- After a function is accepted, the hint is asked for at once.
- One Escape closes the hint and stops the walk (section 9).

**The look** (`docs/decisions/look.md`: neutral tints, the accent kept for
the one main action):
- **The selected blank** is the editor's ordinary selection: the theme's
  `primary` at 22% (nsh's default theme, neutral grey; in the drawings,
  `#171717` at 22% in Light and `#E5E5E5` at 22% in Dark).
- **Blanks still waiting** show their name in the muted text colour
  (`look::Palette::muted`) on a faint wash, the text colour at 8%
  (`ink(8)`). There is no border and no accent.
- **A blank typed into** is ordinary code, with its syntax colours and no
  wash.
- **When the walk ends**, every mark goes. Names left behind look like any
  code.
- **The hint** is as today: the floating surface (`look::float_on`, corners
  of 12), the code font one point under the code size, and the current
  argument bold, over the caret's line.

## 12. Where it works

**Everywhere completion works:** scripts, notebook cells, Quarto and R
Markdown chunks (the cell view), and the Console. All of them share
`completion::lists`, so one path serves them.

**In detail:**
- A `{python}` chunk in an R document follows Python's rules, as its
  completion already does.
- **Notebook cells.** Running a cell moves the keyboard to the next cell,
  which ends the walk.
- **The Console.**
  - The draft is a one-cell document.
  - Minimized, the Console shows one line. Accepting a template that spans
    several lines (`for`, `if`, `while`, `fun`) opens the panel, as the
    kernel and history lists do.
- **Templates are R only.** Neither ty nor the Python kernel sends any,
  and none are added.

## 13. Speed

- **The list itself is unchanged.** No new work is done while it is built.
- **Accepting is as fast as today.**
- **Blanks:**
  - From the session's remembered answers: at once, with no `()` seen
    first.
  - Otherwise they are asked for. They are written only if the answer
    comes **within 300 ms** of accepting (the time the kernel already gets
    in the list, `KERNEL_GRACE`) and nothing was typed or moved since.
  - A later answer is kept for the next time and never written.
- **Remembered answers** are kept per session and emptied when a run ends
  (the code may have redefined something), when the session restarts, and
  when the session changes.
- **On a server**, the round trip may miss 300 ms more often.
  - The remembered answers soften that.
  - If it is still a problem, phase 4 reads a function's arguments as soon
    as it is picked in the list, as its documentation is.

## 14. Daemon and protocol (Phases 2 and 3)

**`call_arguments`** (`session`, `name`) →
`{found, arguments: [{name, required, by_name}]}`.
- `arguments` holds every formal or parameter except `...`, `*args` and
  `**kwargs`, in order.
- `required` is the language's verdict (sections 6 and 7).
- `by_name`: the argument can only be given by name (R after `...`; Python
  keyword-only).
- It runs as a quiet snippet and fails with `kernel_busy` while the
  session runs other code. It never loads a package, imports a module or
  calls the function.
- It belongs in `docs/protocol.md` beside `help_page`.

**Where the code goes:**
- `crates/daemon/src/arguments.rs` (new): the R and Python snippets, as
  `help.rs` holds help's.
- `crates/daemon/src/server/help_calls.rs`: serves the call through
  `quietly`.
- `crates/proto`: the call and its reply.

**The app:**
- In `app/src/editor/language/`:
  - `blanks.rs` (new): the snippet from the arguments (names, `name = `,
    the pipe, the cap), the remembered answers, filling the blanks after
    a function is accepted, and the key checks;
  - `items.rs`: the template's indent, roxygen kinds, `$0`-only items
    staying plain, and template documentation;
  - `completion.rs`: accept, then fill;
  - `signature.rs`: the hint over a selected blank, and Escape.
- `app/src/editor/keys.rs`, `app/src/editor/run.rs`, `app/src/cells.rs`
  and `app/src/panes/bottom/console.rs`: section 9.
- `app/src/editor/popups.rs`: the documentation of templates.

## 15. Tests

No test uses DESeq2 or scanpy unless it is installed in the test kernel;
those parts skip with a message.

**Daemon** (`crates/daemon/tests/arguments.rs`, new):
- It runs against a real kernel, as `CLAUDE.md` asks:
  - R: Ark, else IRkernel;
  - Python: `SANDHILL_TEST_PYTHON` or `tests/.venv`.
- Each part skips with a message when its kernel is missing.
- Folders come from `common::tempdir()`.
- Nothing is installed, and the history is left without a trace (as
  `help.rs` checks).
- **R fixtures**, defined in the live session:
  - a function with a `missing()` default;
  - one with `if (missing(x)) stop(...)`;
  - an S3 generic with a default method;
  - an S4 generic made with `setGeneric`;
  - a function using `match.call()`;
  - arguments after `...`;
  - a primitive (`length`).
- **R from base R and stats:** `plot`, `merge`, `lm`, `library`,
  `vapply`, `c`.
- **R:** a `pkg::name` whose package isn't loaded gives `found: false`, and
  the package stays unloaded.
- **Python fixtures:**
  - a function with positional, positional-only, keyword-only, `*args` and
    `**kwargs` arguments;
  - a bound and an unbound method;
  - a name not yet imported gives `found: false`, and nothing is imported.
- **Python:** pandas' `read_csv`, where installed.
- **The kernel is busy:** the call says `kernel_busy`.

**Ark's contract** (`crates/daemon/tests/lsp.rs`): the installed Ark still
sends the six templates with these blanks. This catches a newer Ark in the
Mac build.

**App** (`cargo test` in `app/`):
- Unit tests for:
  - the template indent (tab, line indent, roxygen `#' `);
  - the order of a template and its keyword;
  - writing blanks (names, `name = ` after a left-out argument, the pipe,
    brackets typed, value arguments, the cap).
- Headless tests in the style of `completion.rs`'s fixtures:
  - accept `for`: `variable` is selected;
  - Tab and Shift+Tab;
  - Tab with the list open (Q604);
  - Return accepting inside a blank keeps the walk;
  - one Escape stops the walk and closes the hint;
  - ⌘↵ with an untouched blank runs nothing;
  - the walk ends when the caret leaves;
  - after the last Tab, Tab opens the list again.

**Sandhill's copy of nsh:** unit tests for changes 1 to 3 beside
`snippet.rs`'s.

**By hand, by Juanjose (human data only):**
- a DESeq2 script on the airway counts (human airway cells);
- a scanpy notebook on pbmc3k (human blood cells);
- a Quarto chunk;
- the Console, minimized and open.

## 16. Phases

**1. Templates (small; the first to try).**
- R's `if`, `while`, `for` and `fun`, and roxygen tags with blanks.
- `else` and `repeat` with the caret placed.
- The tab fixed.
- The three changes to Sandhill's copy of nsh.
- The key rules and the look.
- The hint over a blank.
- Scripts, cells, chunks and the Console.
- No daemon change.

**2. R function arguments.**
- `call_arguments` for R and its tests.
- Filling the blanks after accepting, within 300 ms, with remembered
  answers.
- The writing rules: pipe, brackets, value arguments, cap and `name = `.

**3. Python function arguments.**
- `call_arguments` for Python and its tests.
- ty's signature when the kernel can't answer, and the overload rule.

**4. Only if needed: reading ahead.** A function's arguments are read when
it is picked in the list, so slow servers miss the limit less often.

## 17. Decision to record once approved

**In `docs/decisions/editor-and-kernels.md`, under "Completion,
documentation and Help", dated 2026-12-04:**

> Completion fills templates and a function's required arguments as
> blanks you Tab through (Juanjose, 2026-12-04); the plan is
> `docs/design/completion-blanks-plan.md`, waiting for approval.

**In the 2026-11-13 line, these words are marked as replaced, not
deleted:**

> accepted functions get `()` with the cursor inside (Ark's snippets
> become plain text)

They become:

> accepted functions get `()` with the cursor inside (Ark's snippets
> become plain text) [replaced on 2026-12-04: templates and required
> arguments become blanks, see below]

**Three settled rules gain an exception, written in place and dated:**
- In the same 2026-11-13 line, "(Tab opens it at once)" becomes:

  > (Tab opens it at once; while blanks are being filled, Tab moves
  > between them instead [2026-12-04])

- In the hint's rule of 2026-11-26, after "and Escape does nothing
  else":

  > [2026-12-04: while blanks are being filled, the same Escape also
  > stops them]

- In the Console's rule of 2026-12-03, after "Enter runs finished code
  and adds a `+` line (`...` in Python) to unfinished code":

  > [2026-12-04: while a blank is untouched, Enter selects it and runs
  > nothing]

**Once Q602 to Q604 are answered**, the decision adds the rules they settle:
- which R arguments count;
- Tab with the list open;
- one Escape stops the blanks and closes the hint;
- untouched blanks never run.

## 18. Questions for Juanjose (on the plan page)

- **Q602.** Approve the plan, or change it (with a note).
- **Q603.** How strict R's rule is.
  - **A. Only what R really needs** (recommended): rules 1 to 5, giving
    `results(object)`.
  - **B. Every argument without a default:** rules 1 and 2, giving
    `DESeq(object, betaPrior = betaPrior, …)` and `plot(x, y)`.
    `results` has seven, over the cap of six, so it gets `()` with no
    blanks.
  - Python has no such choice: an argument with no default is always
    required there.
- **Q604.** Tab while the list is open over a blank.
  - **A. Tab goes to the next blank** and keeps what you typed; Return
    takes the suggestion (recommended). This is what the drawing of `for`
    showed: type `gene`, then Tab.
  - **B. Tab takes the suggestion** and stays in the blank; a second Tab
    goes on. This is what VS Code does.
  - **C. Tab takes the suggestion and goes on** in one press.

## 19. Not in this plan

- Python templates (`for`, `def`): neither ty nor the kernel sends any.
- Backspace on an untouched blank removing it with its comma.
- Blanks for classes in Python (`pd.DataFrame`). Classes get no `()`
  today, and that stays.
- Ark's own signature from its language server while R is busy. Whether
  Ark answers then was not checked; the time limit covers it either way.

## 20. What was not checked

- Nothing was built or run: not the app, not a kernel, not a test.
  Everything here comes from reading the code and the sources linked
  above.
- The selection colour in the drawings was read from nsh's theme code (the
  theme's `primary` at 22%), not seen on screen.
- Some examples were read from the packages' current source on GitHub, not
  from the installed copies:
  - DESeq2's, from `devel`;
  - scanpy's and pandas', from `main`.

  The tests confirm them where the packages are installed.
- Whether `inspect.signature` sees through scanpy's decorators, and how ty
  writes defaults and overloads in its signatures. If the kernel can't
  tell, ty's signature is used; if neither can, `()`.
- The sizes of the three nsh changes are estimates from reading nsh
  0.8.1's code.
