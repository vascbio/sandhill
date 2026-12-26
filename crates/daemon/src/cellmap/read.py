    import json
    import re
    import numpy as np
    import pandas as pd

    def select(matrix, columns, dtype, rows=slice(None)):
        if isinstance(matrix, pd.DataFrame):
            return matrix.iloc[rows, columns].to_numpy(dtype=dtype, na_value=np.nan, copy=True)
        if hasattr(matrix, "tocsr") and matrix.format not in ("csr", "csc"):
            matrix = matrix.tocsr()
        if is_subset(matrix):
            selected = read(matrix, rows, columns)
        else:
            selected = matrix[rows, :][:, columns] if not isinstance(rows, slice) else matrix[:, columns]
        if hasattr(selected, "toarray"):
            selected = selected.toarray()
        return np.array(selected, dtype=dtype, order="C", copy=True)

    def samples(length, maximum):
        return np.linspace(0, length - 1, min(length, maximum), dtype=np.intp)

    def column_kind(series):
        if isinstance(series.dtype, pd.CategoricalDtype) or pd.api.types.is_bool_dtype(series):
            return "category"
        if pd.api.types.is_integer_dtype(series) or pd.api.types.is_float_dtype(series):
            return "number"
        if pd.api.types.infer_dtype(series, skipna=True) in ("string", "unicode", "empty"):
            return "category"
        return None

    def categories(series, with_codes):
        if isinstance(series.dtype, pd.CategoricalDtype):
            codes = series.cat.codes.to_numpy() if with_codes else None
            return series.cat.categories, codes
        if with_codes:
            codes, labels = pd.factorize(series)
            return labels, codes
        labels = series.unique()
        return labels[~pd.isna(labels)], None

    def numbers(series, copy=False):
        return series.to_numpy(dtype="<f8", na_value=np.nan, copy=copy)

    # Whether an object has an X, without a view making its own copy of it.
    def has_x():
        base = getattr(obj, "_adata_ref", None) if obj.is_view else obj
        return (obj if base is None else base).X is not None

    # The places with expression values, the one scanpy plots from first.
    def matrices():
        found = [dict(kind="raw")] if obj.raw is not None else []
        if has_x():
            found.append(dict(kind="x"))
        return found + [dict(kind="layer", name=str(name)) for name in keys(obj.layers)]

    def matrix_var(which):
        if which not in matrices():
            return None
        return obj.raw.var if which["kind"] == "raw" else obj.var

    # One gene's value in every cell. An ordinary slice, so that sparse,
    # dense and on-disk matrices all answer it. A matrix kept on disk cell
    # by cell is read a block of cells at a time. A subset's column is read
    # from the object it was made from: anndata copies the cells' table and
    # all of `raw` to make a subset of it with one gene.
    def gene_values(which, gene):
        if which["kind"] == "raw":
            matrix = obj.raw.X
        elif which["kind"] == "x":
            matrix = stored(obj, "X")
        else:
            matrix = stored(obj.layers, next(k for k in keys(obj.layers) if str(k) == which["name"]))
        if matrix.shape[0] != cells:
            raise ValueError("this matrix does not have the object's cells")
        rows = slice(None)
        if is_subset(matrix):
            matrix, rows, gene = matrix.subset_of, matrix.rows, matrix.columns[gene]
        if hasattr(matrix, "iloc"):
            matrix = matrix.to_numpy()
        held = matrix.shape[0]
        on_disk = hasattr(matrix, "format") and not hasattr(matrix, "tocsr")
        block = 50_000 if on_disk and matrix.format == "csr" else max(held, 1)
        values = np.empty(held, dtype="<f8")
        for start in range(0, held, block):
            part = matrix if block >= held else matrix[start:start + block]
            if hasattr(part, "tocsr") and part.format not in ("csr", "csc"):
                part = part.tocsr()
            part = part[:, gene:gene + 1]
            if hasattr(part, "compute"):
                part = part.compute()
            if hasattr(part, "toarray"):
                part = part.toarray()
            values[start:start + block] = np.asarray(part, dtype="<f8").reshape(-1)
        values = values[rows]
        values[~np.isfinite(values)] = np.nan
        return values

    # The genes' symbols, when their names are Ensembl IDs.
    def gene_symbols(var):
        names = [str(name) for name in var.index]
        ids = sum(re.match(r"ENS[A-Z]*G[0-9]", name) is not None for name in names)
        if ids * 2 <= len(names):
            return None
        for wanted in ("gene_symbols", "gene_symbol", "gene_name", "gene_names", "feature_name",
                       "symbol", "symbols", "gene_short_name", "hgnc_symbol"):
            for index, label in enumerate(var.columns):
                if str(label).lower() == wanted and column_kind(var.iloc[:, index]) == "category":
                    return texts(var.iloc[:, index].astype("string"))
        return None

    def texts(values):
        return values.to_numpy(dtype=object, na_value=None).tolist()

    # The positions of two components, as the map draws them.
    def positions(target, embedding, components):
        matrix = obj.obsm[embedding]
        if not map_matrix(matrix) or max(components) > matrix.shape[1]:
            raise ValueError("these components are not available in the embedding")
        with np.errstate(over="ignore", invalid="ignore"):
            points = select(matrix, np.subtract(components, 1), "<f4")
        missing = ~np.isfinite(points).all(axis=1)
        points[missing, :] = np.nan
        points.tofile(target)
        return missing.sum()

    # Beside what was asked for, the positions as they are in the same
    # moment, for the map to compare with those it shows.
    def positions_too(embedding, components):
        if embedding and embedding in obj.obsm:
            matrix = obj.obsm[embedding]
            if map_matrix(matrix) and max(components) <= matrix.shape[1]:
                positions(file + ".positions", embedding, components)

    obj, code = walk(path)
    if not is_anndata(obj):
        raise TypeError("the variable is not an AnnData object")
    cells = obj.n_obs
    too_large = cells > max_cells
    if too_large and mode != "describe":
        raise ValueError("this object has more than 10 million cells and is too large to map")

    if mode == "describe":
        has_genes = bool(len(obj.var_names) or (obj.raw is not None and len(obj.raw.var_names)))
        result = dict(kind="ann_data", cells=cells, too_large=too_large,
                      embeddings=[], columns=[], has_genes=has_genes, matrices=[])
        if not too_large:
            for which in matrices():
                result["matrices"].append(dict(matrix=which, genes=len(matrix_var(which))))
            for name, matrix in map_embeddings(obj):
                rows, columns = matrix.shape
                sample = select(matrix, samples(columns, 64), "<f8", rows=samples(rows, 32))
                result["embeddings"].append(dict(name=name, components=columns, fingerprint=dict(
                    cells=cells, shape=[rows, columns], sample_hash=sample.tobytes().hex())))
            seen = set()
            for label, series in obj.obs.items():
                name = str(label)
                if name in seen:
                    continue
                seen.add(name)
                kind = column_kind(series)
                if kind == "number":
                    values = int(np.isfinite(numbers(series)).sum())
                elif kind == "category":
                    labels, _ = categories(series, False)
                    values = len(labels)
                else:
                    continue
                info = dict(name=name, kind=kind, values=values)
                if isinstance(series.dtype, pd.CategoricalDtype):
                    palette = obj.uns.get(f"{name}_colors")
                    if isinstance(palette, np.ndarray) and palette.ndim == 1:
                        palette = palette.tolist()
                    if isinstance(palette, (tuple, list)) and len(palette) == values:
                        if all(isinstance(color, str) for color in palette):
                            info["colors"] = list(palette)
                result["columns"].append(info)
        with open(file, "w", encoding="utf-8") as target:
            json.dump(result, target, separators=(",", ":"))
        print("SANDHILL_CELLMAP\tdescribe")
    elif mode == "points":
        missing = positions(file, embedding, components)
        if beside:
            positions_too(*beside)
        print(f"SANDHILL_CELLMAP\t{cells}\t{missing}")
    elif mode == "genes":
        var = matrix_var(which)
        if var is None:
            print("SANDHILL_CELLMAP\tabsent")
            return
        names = dict(names=texts(var.index.astype("string")), symbols=gene_symbols(var))
        with open(file, "w", encoding="utf-8") as target:
            json.dump(names, target, separators=(",", ":"))
        print(f"SANDHILL_CELLMAP\t{len(var)}")
    elif mode == "gene":
        var = matrix_var(which)
        found = [] if var is None else np.flatnonzero(np.asarray(var.index == column)).tolist()
        if len(found) > 1 and not nth:
            print(f"SANDHILL_CELLMAP\tshared\t{len(found)}")
            return
        if not found or nth > len(found):
            print("SANDHILL_CELLMAP\tabsent")
            return
        gene_values(which, found[max(nth, 1) - 1]).tofile(file)
        positions_too(embedding, components)
        print(f"SANDHILL_CELLMAP\t{cells}\tnumber")
    elif mode == "column":
        index = next((i for i, label in enumerate(obj.obs.columns) if str(label) == column), None)
        if index is None:
            print("SANDHILL_CELLMAP\tabsent")
            return
        data = obj.obs.iloc[:, index]
        kind = column_kind(data)
        if kind == "number":
            values = numbers(data, copy=True)
            values[~np.isfinite(values)] = np.nan
            values.tofile(file)
        elif kind == "category":
            labels, codes = categories(data, True)
            with open(file, "wb") as target:
                np.asarray(codes, dtype="<i4").tofile(target)
                target.write(json.dumps(pd.Index(labels).astype(str).tolist(), separators=(",", ":")).encode("utf-8"))
        else:
            raise TypeError("this column cannot colour the map")
        positions_too(embedding, components)
        print(f"SANDHILL_CELLMAP\t{cells}\t{kind}")
    else:
        with open(file, "w", encoding="utf-8") as target:
            target.write(json.dumps(texts(obj.obs_names.astype("string")), separators=(",", ":")))
        if embedding:
            import builtins
            import os
            from importlib import metadata
            positions_too(embedding, components)
            about = dict(code=code, on_disk=bool(obj.isbacked), folder=os.getcwd(),
                         sparse=hasattr(obj.obsm.get(embedding), "toarray"),
                         variables=[str(name) for name in ns],
                         reserved=dir(builtins) + ["In", "Out", path[0]],
                         columns=[str(name) for name in obj.obs.columns],
                         packages={})
            try:
                about["packages"]["matplotlib"] = metadata.version("matplotlib")
            except metadata.PackageNotFoundError:
                pass
            with open(file + ".object", "w", encoding="utf-8") as target:
                json.dump(about, target)
        print(f"SANDHILL_CELLMAP\t{cells}")
