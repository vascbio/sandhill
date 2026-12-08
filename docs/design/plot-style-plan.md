# Use PubOmixR when AI makes a plot

Proposed for Juanjose, 2026-11-26. Juanjose chose a reusable ggplot theme and an instruction for every agent. Write the style into the script so the same data and package version give the same picture outside Sandhill.

## 1. One line for any ggplot

```r
p + PubOmixR::theme_pubomixr()
```

Give `theme_pubomixr(base_size = 13, base_family = "")` the settled Explore look. Start with ggplot2’s classic theme, a thin black frame (0.2), black axis text, no grid, a centred title and the legend below. The two arguments let people change the text size and font. An empty family uses R’s usual font. The `theme_` prefix makes this easy to find beside ggplot2’s own themes.

Add `scale_colour_pubomixr()` for points and lines and `scale_fill_pubomixr()` for filled shapes. Both take the same choice. Add a scale only where the plot maps data to colour or fill.

| Choice | What it shows |
| --- | --- |
| `"groups"` (default) | ggsci’s D3 category10 for up to ten groups, category20 for 11–20, then extra Dark 3 colours as Explore does today. |
| `"change"` | Up red `#E41A1C`, down blue `#1F78B4`, unchanged `grey70`. Match by name so sorting the data cannot swap the colours. Support the volcano’s weaker up and down categories in `#FB9A99` and `#A6CEE3`. |
| `"continuous"` | Low to high through blue, light blue, white, light red and red. Let the caller set the limits so a correlation plot can keep its current range. |

Share one palette, with `pubomixr_palette()` returning plain colours for heatmaps. The existing ggplot-based `viz` functions should use the theme internally and keep their labels, legends, border options, gradient directions and custom colours. HOMER uses ComplexHeatmap. Skip a session helper. People can already use `ggplot2::theme_set(PubOmixR::theme_pubomixr())`. Sandhill makes no change at R startup.

## 2. What the agents hear

Put one switch in **Welcome → General**, labelled **Use PubOmixR for AI-made R plots**, on by default for all projects opened from this Mac. Apply the choice when starting a conversation, including on a connected server. With it off, omit the paragraph below. An explicit request for PubOmixR still works either way.

> When writing R plot code, keep any style the user chose. For an unstyled ggplot, use the matching PubOmixR function when one fits, e.g. `PubOmixR::vizVolcano()` or `PubOmixR::vizEnrichment()`. Otherwise write `+ PubOmixR::theme_pubomixr()` into the code and add the matching PubOmixR colour or fill scale for mapped data. Leave base R and Python plots alone. If this R lacks PubOmixR 0.2.0 or later, say so and offer to install or update it through Sandhill’s package tools. Wait for permission.

Keep one copy of the paragraph for the conversation instructions in `crates/daemon/src/agents.rs` and the tool connection in `mcp/mod.rs`. Include Explore’s separate instructions and keep its templates first. An on-demand bio guide saves words, but an ordinary scatterplot may never trigger it. Leave examples in package help.

## 3. Order and checks before release

1. **PubOmixR first, locally.** Save reference pictures for each ggplot function and enrichment layout, including custom colours and open borders. The package’s `testthat` tests inspect plot objects and layers. It has sample PNGs but no automated picture comparisons. Repeat with identical data, random seed, fonts, size and graphics device. Investigate any difference.
2. **Check the package.** Work in a throwaway R library. Installing into Juanjose’s R requires his permission. Test theme defaults, size and font, reordered labels, 10/11/20/21 groups and gradient endpoints and middle for both scales. Bump PubOmixR from 0.1.0 to **0.2.0** for the new public functions. Add ggsci to `Imports` in `DESCRIPTION`, give each function a runnable example and show a grouped plot in the README. Regenerate help and `NAMESPACE` exports with roxygen2. Run the existing tests and `R CMD check` on the source package with its CRAN and Bioconductor dependencies and the optional packages needed by the plot tests.
3. **Make the update available.** After Juanjose approves the local pictures and gives the word, push PubOmixR to GitHub. Then change `PUBOMIXR` in `crates/daemon/src/quick/setup.rs` from `76c88aa` to the exact published commit. Getting Ready currently counts any installed copy. For the selected R, show **Install PubOmixR** when absent and **PubOmixR 0.1.0 installed · Update to 0.2.0** for the older copy. Reuse Sandhill’s existing GitHub update check and package confirmation. If the old copy is loaded, prompt to restart R after updating.
4. **Move Sandhill’s plots with the new pin.** Volcano and pathway results already call PubOmixR. Replace the shared styling in `crates/daemon/assets/quick/quick.R`, embedded by `quick/run.rs` and used by Explore and guided analyses. Keep table-specific layouts, cutoffs and heatmap limits. Compare the old and new pictures, including an imported enrichment table. Check missing, old and ready package states. In a temporary project and library, run a real R session, draw a grouped ggplot with the explicit theme and scale, and require a plot back without error.
5. **Check delivery.** Capture what Claude Code and Codex receive in project and Explore chats. Check the exact paragraph arrives with the switch on and neither instruction path contains it with the switch off. Apply the same check before any paused agent returns. These tests prove delivery. Only trying the agent shows whether it follows the words. Push Sandhill only on Juanjose’s word.

Juanjose can try these in fresh chats with the switch on and inspect the code returned.

- “Make a volcano plot from my DESeq2 results.” Look for `vizVolcano()`.
- “Plot petal length against petal width in iris, coloured by species.” Look for the theme and group colour scale. Rerun the saved code outside Sandhill with PubOmixR 0.2.0.
- “Add a title to my ggplot. Keep my dark background and purple points.” Only the title should change.

## 4. Other plotting systems

Base R plots keep their usual appearance. A later Python version would need a Matplotlib style for fonts, axes and frame, plus matching named colours and a continuous colour map. Seaborn and Scanpy would need examples and picture checks for their own palette settings. That would be a separate choice for Juanjose.

## 5. Proposed decision wording

- **window.md, Explore’s plot style.** “Explore and guided analyses get their shared theme and colours from the pinned PubOmixR package. Each figure keeps its own labels, limits and layout.”
- **agents.md, Conversations.** “Use PubOmixR for AI-made R plots is on by default in Welcome → General. Agents write the chosen style into ggplot code and respect the user’s styling. Changing the switch applies to new conversations.”

## 6. Questions for Juanjose

- **Names.** Use `theme_pubomixr()` and the two `scale_` names, or the package’s mixed-case style such as `themePubOmixR()`? Recommend the ggplot2 names so people can find them beside other themes and scales. Skip the session helper.
- **Switch.** One choice in General or a choice in every project? Recommend General, on by default, so Juanjose can ask for a plot without repeating the instruction.
- **Sandhill’s figures.** Move them with the new pin or in a later change? Recommend moving them with the pin once the before-and-after pictures match.
- **Release timing.** Recommend approving the package pictures first, then authorizing the PubOmixR push. Once that commit is on GitHub, move the Sandhill pin locally and ask separately before pushing Sandhill.

## Juanjose's answers (2026-11-26)

- **Names:** `theme_pubomixr()`, `scale_colour_pubomixr()` and `scale_fill_pubomixr()`; no session helper.
- **Switch:** "Use PubOmixR for AI-made R plots" in Welcome → General, on by default.
- **Sandhill's own figures:** move to the shared theme together with the new pin, once the before-and-after pictures match.
- **Timing:** build the theme in PubOmixR now, locally only, for Juanjose to look at. Pushing PubOmixR, then building and pushing Sandhill's side, each wait for Juanjose's word.


## Built (2026-11-26)

Sandhill pins PubOmixR 0.3.4 at `072bcf5e942d5b2b0909b237e643063f2543505d` (2026-12-07, colour bar labels that never touch and GSEA bars coloured by direction, Q930; 0.3.3 at `e85496457dc722779acdc8238b7e37dd914d5be1` (no bold text in any figure), 0.3.2 at `4dc6baad2f52792e798101dec4afa5a4779aa6a6` (the volcanoes' counts plain), 0.3.1 at `3a34eab3467e8a726450da69719a2373bfaa34a1` (Q916), 0.3.0 at `44f1a001d617df233f059cff9b498b7e0af682b2` and 0.2.0 at `1e7a62d436b5a05e06d41926a9e14e6f94997f47` before, `docs/design/figure-options-plan.md`). The daemon reports the selected R’s installed version and offers the pinned update through package confirmation. Explore and guided analyses use the shared style. A real R kernel test draws a grouped ggplot. Tests capture both sets of instructions received by Claude Code and Codex in project and Explore chats. Repeat those delivery checks before bringing back a paused agent.

The UI thread has two rows left. General reads `settings::general().use_pubomixr_for_ai_plots` and saves the switch with `settings::save_flag(settings::USE_PUBOMIXR_FOR_AI_PLOTS, on)`. The app sends this Mac’s choice with each new chat, including chats on a connected server.

Getting Ready reads `QuickReadiness.r.pubomixr`. Show **Install PubOmixR** for `Missing`, **PubOmixR 0.1.0 installed · Update to 0.2.0** for `Older` (use its reported version), and the installed version for `Ready`. A missing status means the check is unavailable. Use the package confirmation for the selected R and library. After updating a loaded old copy, prompt to restart R.
