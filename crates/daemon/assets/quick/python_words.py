"""Counts in the Python Guide's explanations."""


def counted(count, singular, plural):
    if not count:
        return f"no {plural}"
    return f"{count:,} {singular if count == 1 else plural}"


def sample_shortfall(count, condition, min_cells=None):
    if min_cells is None:
        if not count:
            return f"There are no {condition} samples."
        return f"There is only 1 {condition} sample."
    if not count:
        return f"No {condition} sample has {min_cells:,} or more of them."
    verb = "sample has" if count == 1 else "samples have"
    return f"Only {count:,} {condition} {verb} {min_cells:,} or more of them."


def kept_cells(retained, cells, sample):
    if not retained:
        return f"Kept no cells in {sample}"
    return f"Kept {retained:,} of {counted(cells, 'cell', 'cells')} in {sample}"


def sccoda_cell_types_shortfall(count):
    reason = ("Only 1 cell type is present in this comparison." if count else
              "No cell types are present in this comparison.")
    return f"{reason} scCODA needs at least 2 cell types."
