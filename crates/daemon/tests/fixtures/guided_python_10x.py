"""Make small Cell Ranger inputs with RNA, antibody and other rows."""
import gzip
import sys
from pathlib import Path

import h5py
import numpy as np
from scipy import io, sparse


root = Path(sys.argv[1])
barcodes = ["AA-1", "CC-1", "GG-1"]
features = [
    ("gene1", "MT-CO1", "Gene Expression"),
    ("gene2", "ACTB", "Gene Expression"),
    ("adt1", "CD3", "Antibody Capture"),
    ("guide1", "Guide", "CRISPR Guide Capture"),
]
counts = sparse.csc_matrix(np.array([[1, 0, 2], [5, 4, 3], [50, 40, 30], [0, 9, 0]], dtype=np.int32))


def write_folder(folder):
    folder.mkdir(parents=True)
    with gzip.open(folder / "features.tsv.gz", "wt") as out:
        out.writelines("\t".join(row) + "\n" for row in features)
    (folder / "barcodes.tsv").write_text("\n".join(barcodes) + "\n")
    with gzip.open(folder / "matrix.mtx.gz", "wb") as out:
        io.mmwrite(out, counts)


def write_h5(path, filtered):
    path.parent.mkdir(parents=True, exist_ok=True)
    with h5py.File(path, "w") as out:
        matrix = out.create_group("matrix")
        matrix["data"] = counts.data
        matrix["indices"] = counts.indices
        matrix["indptr"] = counts.indptr
        matrix["shape"] = counts.shape
        matrix["barcodes"] = np.array(barcodes, dtype="S")
        if not filtered:
            matrix["filtered_barcodes"] = np.array([True, False, True])
        feature = matrix.create_group("features")
        for key, values in zip(("id", "name", "feature_type"), zip(*features)):
            feature[key] = np.array(values, dtype="S")
        feature["genome"] = np.array(["GRCh38"] * len(features), dtype="S")


write_folder(root / "folder_sample/outs/filtered_feature_bc_matrix")
write_folder(root / "raw_sample/outs/raw_feature_bc_matrix")
write_h5(root / "h5_sample/outs/filtered_feature_bc_matrix.h5", filtered=True)
# An explicit barcode mask must still be respected after a file is renamed.
write_h5(root / "renamed_sample/outs/filtered_feature_bc_matrix.h5", filtered=False)
