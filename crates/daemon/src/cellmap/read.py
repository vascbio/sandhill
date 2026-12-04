    import json
    import numpy as np
    import pandas as pd

    def select(matrix, columns, dtype, rows=slice(None)):
        if isinstance(matrix, pd.DataFrame):
            return matrix.iloc[rows, columns].to_numpy(dtype=dtype, na_value=np.nan, copy=True)
        if hasattr(matrix, "tocsr") and matrix.format not in ("csr", "csc"):
            matrix = matrix.tocsr()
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

    obj, _ = walk(path)
    if not is_anndata(obj):
        raise TypeError("the variable is not an AnnData object")
    cells = obj.n_obs
    too_large = cells > max_cells
    if too_large and mode != "describe":
        raise ValueError("this object has more than 10 million cells and is too large to map")

    if mode == "describe":
        has_genes = bool(len(obj.var_names) or (obj.raw is not None and len(obj.raw.var_names)))
        result = dict(kind="ann_data", cells=cells, too_large=too_large,
                      embeddings=[], columns=[], has_genes=has_genes)
        if not too_large:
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
        matrix = obj.obsm[embedding]
        if not map_matrix(matrix) or max(components) > matrix.shape[1]:
            raise ValueError("these components are not available in the embedding")
        with np.errstate(over="ignore", invalid="ignore"):
            points = select(matrix, np.subtract(components, 1), "<f4")
        missing = ~np.isfinite(points).all(axis=1)
        points[missing, :] = np.nan
        points.tofile(file)
        print(f"SANDHILL_CELLMAP\t{cells}\t{missing.sum()}")
    elif mode == "column":
        index = next((i for i, label in enumerate(obj.obs.columns) if str(label) == column), None)
        if index is None:
            raise KeyError(f"no column named {column}")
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
        print(f"SANDHILL_CELLMAP\t{cells}\t{kind}")
    else:
        barcodes = obj.obs_names.astype("string").to_numpy(dtype=object, na_value=None)
        with open(file, "w", encoding="utf-8") as target:
            target.write(json.dumps(barcodes.tolist(), separators=(",", ":")))
        print(f"SANDHILL_CELLMAP\t{cells}")
