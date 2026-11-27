"""Read sample factors using the same table requests as the R Guide."""


def sheet_column_names(fields):
    fields = [str(value) if value is not None else "" for value in fields]
    first_blank = True
    for i, field in enumerate(fields):
        if not field:
            fields[i] = "id" if first_blank else f"column_{i + 1}"
            first_blank = False
    reserved = set(fields)
    used = set()
    for i, name in enumerate(fields):
        if name in used:
            number = 1
            while f"{name}.{number}" in reserved:
                number += 1
            fields[i] = f"{name}.{number}"
            reserved.add(fields[i])
        used.add(fields[i])
    return fields


def load_guide_sheet(request):
    from IPython import get_ipython
    import pandas as pd

    file = Path(request["file"])
    ext = file.name.lower().removesuffix(".gz").rsplit(".", 1)[-1]
    try:
        if ext == "json":
            with file.open(encoding="utf-8") as source:
                header, *rows = json.load(source)
            data = pd.DataFrame(rows, columns=sheet_column_names(header), dtype="string").replace("", pd.NA)
        else:
            sep = "\t" if ext in ("tsv", "tab") else ","
            if ext == "txt":
                open_text = gzip.open if file.suffix.lower() == ".gz" else open
                with open_text(file, "rt", encoding="utf-8-sig") as source:
                    first = next((line for line in source if line.strip()), "")
                if first.count("\t") > first.count(","):
                    sep = "\t"
            # Read the header as values so duplicate and empty names can
            # be repaired the same way as in R. Keep IDs like 001 as text.
            data = pd.read_csv(file, sep=sep, header=None, dtype="string", encoding="utf-8-sig",
                               keep_default_na=False, compression="gzip" if file.suffix.lower() == ".gz" else None)
            data.columns = sheet_column_names(data.iloc[0].to_list())
            data = data.iloc[1:].reset_index(drop=True).replace(["", "NA"], pd.NA)
    except (OSError, ValueError, UnicodeError, IndexError) as error:
        raise GuideProblem("Could not read the table. Check that the file has a header and one value per column.") from error
    get_ipython().user_ns[request["name"]] = data
    return {"table": describe_guide_csv(request["name"], data, data.columns)}


def guide_sheet_factors(request):
    from IPython import get_ipython
    import pandas as pd

    name = request["table"]
    data = get_ipython().user_ns.get(name)
    if not isinstance(data, pd.DataFrame):
        raise GuideProblem(f"Could not find the table '{name}'.")
    key = request["key"]
    fields = [request["value"]] if request["action"] == "pairs" else [c for c in data.columns if c != key]
    for column in [key, *fields]:
        if column not in data:
            raise GuideProblem(f"The table has no column named '{column}'.")
    ids = data[key].astype("string")
    present = ids.notna() & ids.ne("")
    if request["action"] == "factors" and ids[present].duplicated().any():
        raise GuideProblem("The sample sheet lists the same sample more than once.")
    factors = []
    for field in fields:
        values = data[field].astype("string")
        use = present & values.notna() & values.ne("")
        assignments = list(zip(ids[use], values[use]))
        factors.append(dict(name=field, levels=list(dict.fromkeys(values[use])), assignments=assignments))
    if request["action"] == "pairs":
        return {"pairs": factors[0]["assignments"]}
    return {"factors": factors}
