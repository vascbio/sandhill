    def map_matrix(matrix):
        if len(getattr(matrix, "shape", ())) != 2 or matrix.shape[1] < 2:
            return False
        if hasattr(matrix, "dtypes"):
            return all(getattr(dtype, "kind", "") in ("b", "i", "u", "f") for dtype in matrix.dtypes)
        return getattr(getattr(matrix, "dtype", None), "kind", "") in ("b", "i", "u", "f")

    def map_embeddings(obj):
        return [(name, matrix) for name, matrix in obj.obsm.items() if map_matrix(matrix)]
