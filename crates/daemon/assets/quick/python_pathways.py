"""Enrichment from the finished comparison and a checked, project-local library."""
import hashlib
import math
import os


PATHWAY_REFERENCES = {entry["library"]: entry for entry in json.loads(PATHWAY_REFERENCE_JSON)}
PATHWAY_COMPARE = "Run Compare conditions to make the saved results for Pathways."
ORA_COLUMNS = ("term_id", "term_name", "GeneRatio", "BgRatio", "FoldEnrichment",
               "pvalue", "p.adjust", "geneID", "Count", "Groups", "Database", "Version")
GSEA_COLUMNS = ("term_id", "term_name", "setSize", "enrichmentScore", "NES",
                "pvalue", "p.adjust", "core_enrichment", "Groups", "Database", "Version")
PATHWAY_NUMBERS = {"FoldEnrichment", "pvalue", "p.adjust", "Count", "setSize", "enrichmentScore", "NES"}


def pathway_input(root, relative, message):
    path = root / relative
    if Path(relative).is_absolute() or path.resolve() != path or not path.is_file():
        raise GuideProblem(message)
    return path


def pathway_comparisons(root):
    record = pathway_input(root, GUIDED_RECORD, PATHWAY_COMPARE)
    try:
        analysis = json.loads(record.read_text(encoding="utf-8"))
        compare = next(step for step in analysis["steps"] if step["id"] == "compare")
        if (compare["status"] not in ("done", "warning")
                or compare["requests"][-1]["action"] != "sc_compare_python"):
            raise GuideProblem(PATHWAY_COMPARE)
        cutoffs = compare["facts"]["cutoffs"]
        if cutoffs != compare["requests"][-1]["settings"]["cutoffs"]:
            raise GuideProblem("The gene cutoffs do not match the saved comparison. Run Compare conditions again.")
        padj, lfc = cutoffs["padj"], cutoffs["lfc"]
        if not (0 < padj <= 1 and math.isfinite(lfc) and lfc >= 0):
            raise GuideProblem(PATHWAY_COMPARE)
        seen = set()
        comparisons = []
        for row in compare["facts"]["cell_types"]:
            if not row["compared"]:
                continue
            folder = row["folder"]
            for pair in row["comparisons"]:
                relative = Path(pair["file"])
                if (relative.parts[:-1] != ("results", "pseudobulk", folder)
                        or not relative.name.startswith("changed_") or relative.suffix != ".csv"
                        or relative in seen):
                    raise GuideProblem(PATHWAY_COMPARE)
                seen.add(relative)
                path = pathway_input(root, relative, "A saved changed genes table is missing. Run Compare conditions again.")
                comparisons.append((row["cell_type"], folder, pair, path))
        return cutoffs, comparisons
    except (StopIteration, KeyError, ValueError, TypeError, IndexError) as error:
        raise GuideProblem(PATHWAY_COMPARE) from error


def pathway_symbols(root, organism):
    from anndata.io import read_elem
    import h5py

    path = pathway_input(root, SC_PYTHON_NAMED, "Run Name the clusters and Compare conditions before Pathways.")
    # Only the saved name-to-symbol index is needed. The expression matrix
    # and the cell labels are already represented in the comparison tables.
    with h5py.File(path, "r") as data:
        var = read_elem(data["var"])
    symbols = var.get("gene_symbol", var.index.to_series()).astype("string").str.strip()
    return symbols.str.capitalize() if organism == "mouse" else symbols.str.upper()


def pathway_tested(path, symbols, np, pd):
    columns = ("log2FoldChange", "pvalue", "padj", "baseMean")
    genes = pd.read_csv(path, dtype={"gene": "string"}, keep_default_na=False,
                        na_values={column: [""] for column in columns})
    if (not {"gene", *columns} <= set(genes) or not genes["gene"].is_unique
            or not genes["gene"].isin(symbols.index).all()):
        raise GuideProblem("A saved changed genes table does not match the named genes. Run Compare conditions again.")
    for column in columns:
        genes[column] = pd.to_numeric(genes[column], errors="raise")
    tested = genes.loc[np.isfinite(genes[list(columns)]).all(axis=1)].copy()
    if not tested[["pvalue", "padj"]].ge(0).all().all() or not tested[["pvalue", "padj"]].le(1).all().all():
        raise GuideProblem("A saved comparison has invalid p-values. Run Compare conditions again.")
    tested["symbol"] = tested["gene"].map(symbols)
    tested = tested.loc[tested["symbol"].notna() & tested["symbol"].ne("")]
    # As in R, one symbol is represented by its most expressed tested row.
    return tested.sort_values(["baseMean", "gene"], ascending=[False, True]).drop_duplicates("symbol")


def pathway_gene_sets(root, library, organism):
    relative = Path("results/genesets") / library["file"]
    label = library["label"]
    path = pathway_input(root, relative, f"{label} is missing from this analysis. Review the gene set download first.")
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(fd, "rb") as source:
            data = source.read(library["bytes"] + 1)
    except OSError as error:
        raise GuideProblem(f"Could not read the saved {label} gene sets. Review the gene set download first.") from error
    if len(data) != library["bytes"] or hashlib.sha256(data).hexdigest() != library["sha256"]:
        raise GuideProblem(f"The saved {label} gene sets are incomplete or damaged. Review the download to replace them.")
    # All pinned files are GMT: term, description, then gene symbols.
    # The downloaded reference is never modified, including for mouse.
    spelling = str.capitalize if organism == "mouse" else str.upper
    pathways = {}
    for line in data.decode("utf-8").splitlines():
        if line:
            term, _, *genes = line.split("\t")
            pathways[term] = {spelling(gene.strip()) for gene in genes if gene.strip()}
    return pathways, relative.as_posix()


def pathway_universe(pathways, tested, min_size, max_size):
    results = {}
    for term, genes in pathways.items():
        members = genes.intersection(tested)
        if min_size <= len(members) <= max_size:
            results[term] = sorted(members)
    return results


def pathway_term(term):
    match = re.search(r"\s+(?:\((GO:\d+)\)|(R-HSA-\d+|WP\d+))$", term)
    return dict(term_id=match[1] or match[2], term_name=term[:match.start()]) if match else dict(term_id=term, term_name=term)


def pathway_table(records, columns, pd):
    table = pd.DataFrame.from_records(records, columns=columns)
    return table.sort_values(["p.adjust", "pvalue", "term_id"])


def pathway_ora(ov, query, tested, pathways, organism, direction, library, pd):
    matching = set(query)
    records = []
    if any(matching.intersection(members) for members in pathways.values()):
        # Keep all returned terms in the CSV. Pass the chosen cutoff only
        # against adjusted values when counting and drawing passing terms.
        results = ov.bulk.geneset_enrichment(
            gene_list=query, pathways_dict=pathways, pvalue_threshold=math.nextafter(1.0, 2.0),
            pvalue_type="adjust", organism=organism.title(), description=library["label"],
            background=tested, outdir=None, cutoff=0.5,
        )
        for result in results.to_dict("records"):
            hits, size = map(int, result["Overlap"].split("/"))
            records.append({
                **pathway_term(result["Term"]), "GeneRatio": f"{hits}/{len(query)}",
                "BgRatio": f"{size}/{len(tested)}", "FoldEnrichment": (hits / len(query)) / (size / len(tested)),
                "pvalue": result["P-value"], "p.adjust": result["Adjusted P-value"],
                "geneID": result["Genes"].replace(";", "/"), "Count": hits, "Groups": direction,
                "Database": library["label"], "Version": str(library["year"]),
            })
    return pathway_table(records, ORA_COLUMNS, pd)


def pathway_gsea(ov, ranking, pathways, organism, settings, library, pd):
    # A set covering the whole ranked list has no outside genes to compare.
    pathways = {term: genes for term, genes in pathways.items() if len(genes) < len(ranking)}
    model = ov.bulk.pyGSEA(
        gene_rnk=ranking, pathways_dict=pathways, processes=1, permutation_num=1000,
        outdir=None, cutoff=0.5, organism=organism.title(), backend="numpy", weight=1.0,
        min_size=settings["min_size"], max_size=settings["max_size"], progress=False,
    )
    model.enrichment(format="png", pval=settings["term_padj"], seed=42)
    records = [{
        **pathway_term(term), "setSize": row["matched_size"], "enrichmentScore": row["es"],
        "NES": row["nes"], "pvalue": row["pval"], "p.adjust": row["fdr"],
        "core_enrichment": row["lead_genes"].replace(";", "/"), "Groups": "gsea",
        "Database": library["label"], "Version": str(library["year"]),
    } for term, row in model.pre_res.res2d.iterrows()]
    return pathway_table(records, GSEA_COLUMNS, pd)


def pathway_draw(ov, panels, title, cutoff, np, pd):
    from matplotlib import pyplot as plt

    height = 4.8 * len(panels)
    figure, axes = plt.subplots(len(panels), 1, squeeze=False, figsize=(8, height))
    figure.subplots_adjust(left=0.12, right=0.58, bottom=0.16 / len(panels), top=1 - 0.17 / len(panels), hspace=0.8)
    for (caption, table), ax in zip(panels, axes[:, 0]):
        passing = table.loc[table["p.adjust"] < cutoff].head(10)
        if passing.empty:
            ax.text(0.0, 0.5, "No terms passed the adjusted p-value cutoff.", transform=ax.transAxes)
            ax.set_title(caption)
            ax.set_axis_off()
            continue
        gsea = "NES" in passing
        hits = passing["core_enrichment"].str.count("/") + 1 if gsea else passing["Count"]
        size = passing["setSize"] if gsea else passing["BgRatio"].str.split("/").str[0].astype(int)
        adjusted = passing["p.adjust"].clip(lower=np.finfo(float).tiny)
        data = pd.DataFrame({
            "Term": passing["term_name"], "P-value": adjusted,
            "logp": -np.log10(adjusted),
            "logc": passing["NES"] if gsea else np.log(passing["FoldEnrichment"]),
            "num": hits, "fraction": hits / size,
        })
        pos = ax.get_position()
        sizes = sorted({int(hits.min()), int(hits.median()), int(hits.max())})
        ticks = sorted({float(data["logp"].min()), float(data["logp"].max())})
        plt.sca(ax)
        ov.bulk.geneset_plot(
            enrich_res=data, num=10, node_size=sizes, cax_loc=[pos.x0, pos.y0 - 0.11 / len(panels), 0.26, 0.018 / len(panels)],
            cax_fontsize=9, fig_title=caption, fig_xlabel="Fraction of genes in the set", figsize=(8, height),
            cmap="YlGnBu", text_knock=2, text_maxsize=42, bbox_to_anchor_used=(0.04, 0.94),
            node_diameter=6, custom_ticks=ticks, ax=ax,
        )
        figure.axes[-1].set_xticks(ticks, [f"{t:.1f}" for t in ticks])
    figure.suptitle(title)
    plt.close(figure)
    return figure


def pathway_methods(settings, library, origin, cutoffs):
    if settings["method"] == "gsea":
        test = ("OmicVerse pyGSEA ranked the tested gene symbols by sign of log2 fold change times "
                "−log10 of the raw p-value. It used 1,000 permutations and seed 42. "
                "The cutoff uses OmicVerse’s false discovery rate (FDR). Positive enrichment favours "
                "the non-reference condition.")
    else:
        test = ("OmicVerse over-representation tested the higher and lower genes separately. "
                f"Changed genes had adjusted p below {cutoffs['padj']:g} and absolute log2 fold change "
                f"above {cutoffs['lfc']:g}. The test used only tested gene symbols as the background "
                "and OmicVerse’s Benjamini–Hochberg adjusted p-values for terms with an overlap.")
    origin_text = {
        "native_human": "The library was made for human genes.",
        "native_mouse": "The library was made for mouse genes.",
        "human_spelling": "The human gene sets used mouse spelling (ISG15 becomes Isg15). "
                          "Spelling does not match genes between species, so some sets are incomplete.",
    }
    return (f" {test} For repeated symbols, the most expressed tested row represented each gene. "
            f"Gene sets: {library['label']}. {origin_text[origin]} Sets needed {settings['min_size']} to "
            f"{settings['max_size']} genes in the tested background. Terms passed with adjusted p below "
            f"{settings['term_padj']:g}.")


def sc_pathways_python(request, context, figures, source=None):
    facts = runtime(context, samples=False)
    directory = Path(request["directory"])
    root = directory.parent.parent
    source = source or root
    settings = request["settings"]
    library = PATHWAY_REFERENCES[settings["library"]]
    organism = request["organism"]
    gsea = settings["method"] == "gsea"
    mouse = organism == "mouse"
    origin = ("native_mouse" if library["native_species"] == "mouse" else
              "human_spelling" if mouse else "native_human")
    cutoffs, comparisons = pathway_comparisons(source)
    facts.update(status="no_comparisons", pathways=[], genesets=[], outputs=[], settings=settings,
                 library=library["label"], organism=organism, gene_set_origin=origin,
                 mouse_note=PATHWAY_MOUSE_NOTE if mouse else None)
    facts["methods"] += pathway_methods(settings, library, origin, cutoffs)
    if mouse:
        facts["checks"].append(check("warning", PATHWAY_MOUSE_NOTE))
    if not comparisons:
        return dict(facts=facts, sentence="No cell types were compared, so there were no pathways to test.", tables=[])

    need_packages(("anndata", "h5py", "numpy", "pandas", "scipy", "matplotlib"))
    stdout = sys.stdout
    with warnings.catch_warnings(), contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        import numpy as np
        import pandas as pd
        import omicverse as ov

        symbols = pathway_symbols(source, organism)
        directions = ["gsea"] if gsea else ["up", "down"]
        stems = [path.stem.removeprefix("changed_") for _, _, _, path in comparisons]
        table_names = iter(compare_names(
            [f"pw_{folder}_{stem}_{direction}" for (_, folder, _, _), stem in zip(comparisons, stems) for direction in directions],
            241, table=True,
        ))
        figure_names = compare_names(
            [f"{'gsea' if gsea else 'enrichment'}-{folder}-{stem}" for (_, folder, _, _), stem in zip(comparisons, stems)],
            250 - len(figures["prefix"]),
        ) if figures else [None] * len(comparisons)
        cache = None
        tables, files, designs = [], [], []
        with guide_plot_style(ov):
            for (label, folder, pair, path), stem, figure_name in zip(comparisons, stems, figure_names):
                higher, lower = pair["higher"], pair["lower"]
                title = f"{label}: {higher} vs {lower}"
                print(f"Finding pathways for {title}…", file=stdout, flush=True)
                tested = pathway_tested(path, symbols, np, pd)
                universe = tested["symbol"].to_list()
                row = dict(cell_type=label, folder=folder, higher=higher, lower=lower,
                           up=0, down=0, tables=[], tested_genes=len(universe))
                facts["pathways"].append(row)
                if gsea:
                    score = np.sign(tested["log2FoldChange"]) * -np.log10(tested["pvalue"].clip(lower=np.finfo(float).tiny))
                    inputs = {"gsea": pd.Series(score.to_numpy(), index=universe) if score.nunique() > 1 else []}
                else:
                    passing = tested["padj"] < cutoffs["padj"]
                    inputs = {
                        "up": tested.loc[passing & (tested["log2FoldChange"] > cutoffs["lfc"]), "symbol"].to_list(),
                        "down": tested.loc[passing & (tested["log2FoldChange"] < -cutoffs["lfc"]), "symbol"].to_list(),
                    }
                panels = []
                pathways = None
                for direction, query in inputs.items():
                    table_name = next(table_names)
                    if len(query) == 0:
                        why = "no usable ranking of tested genes" if gsea else (
                            f"no genes were higher in {higher if direction == 'up' else lower} at the Compare conditions cutoffs"
                        )
                        facts["checks"].append(check("warning", f"{title}: {why}."))
                        continue
                    if cache is None:
                        cache, gene_file = pathway_gene_sets(source, library, organism)
                        facts["genesets"].append(gene_file)
                    if pathways is None:
                        pathways = pathway_universe(cache, set(universe), settings["min_size"], settings["max_size"])
                    if gsea:
                        table = pathway_gsea(ov, query, pathways, organism, settings, library, pd)
                        passing = table["p.adjust"] < settings["term_padj"]
                        row["up"] = int((passing & (table["NES"] > 0)).sum())
                        row["down"] = int((passing & (table["NES"] < 0)).sum())
                        caption = "Gene set enrichment"
                    else:
                        table = pathway_ora(ov, query, universe, pathways, organism, direction, library, pd)
                        row[direction] = int((table["p.adjust"] < settings["term_padj"]).sum())
                        caption = f"Higher in {higher if direction == 'up' else lower}"
                    target = directory / folder / f"{stem}_{direction}.csv"
                    relative = target.relative_to(root).as_posix()
                    row["tables"].append(dict(direction=direction, table=table_name, file=relative))
                    tables.append(dict(describe_guide_csv(table_name, table, set(table) - PATHWAY_NUMBERS), file=relative))
                    files.append((target, table))
                    panels.append((caption, table))
                if panels and figure_name:
                    kind = "Gene set enrichment" if gsea else "Pathway enrichment"
                    designs.append((figure_name, f"{kind}: {title}",
                                    pathway_draw(ov, panels, title, settings["term_padj"], np, pd)))
        saved = []
        if files:
            for folder in {target.parent for target, _ in files}:
                if folder.resolve() != folder:
                    raise GuideProblem("Pathway results must be saved inside the analysis.")
                folder.mkdir(parents=True, exist_ok=True)
            saved = publish_guided_object(directory, None, figures, designs, tables=files)
    facts["outputs"] = facts["genesets"] + [path.relative_to(root).as_posix() for path, _ in files]
    if facts["genesets"]:
        facts["methods"] += f" Read {facts['genesets'][0]} offline."
    terms = sum(row["up"] + row["down"] for row in facts["pathways"])
    if not tables:
        facts["status"] = "no_usable_ranking" if gsea else "no_changed_genes"
        sentence = ("No comparison had a usable ranking of tested genes." if gsea else
                    "No genes passed the Compare conditions cutoffs.")
    else:
        facts["status"] = "tested"
        sentence = (f"{terms:,} {'term passed' if terms == 1 else 'terms passed'} the adjusted p-value cutoff."
                    if terms else "No terms passed the adjusted p-value cutoff.")
    return dict(facts=facts, sentence=sentence, tables=tables, figures=saved)
