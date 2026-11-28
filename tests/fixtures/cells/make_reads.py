#!/usr/bin/env python3
"""Make reads and reference from seeded random DNA. No biological sequences."""

from collections import defaultdict
from pathlib import Path
import gzip
import random

ROOT = Path(__file__).resolve().parent
RNG = random.Random(74356)
DNA = "ACGT"


def bases(n):
    return "".join(RNG.choices(DNA, k=n))


def reverse(sequence):
    return sequence.translate(str.maketrans("ACGT", "TGCA"))[::-1]


def letters(n, width):
    return "".join(DNA[(n >> (2 * shift)) % 4] for shift in range(width))


def whitelist(n, used):
    barcodes = []
    while len(barcodes) != n:
        code = bases(16)
        if code not in used:
            barcodes.append(code)
            used.add(code)
    return barcodes


genome = bases(100_000)
with (ROOT / "genome.fa").open("w") as file:
    file.write(">chr1\n")
    for i in range(0, len(genome), 80):
        file.write(genome[i:i + 80] + "\n")

symbols = ["MT-TEST", "RPLTEST", "HBTEST"] + [f"Toy{i}" for i in range(4, 13)]
gtf = []


def feature(gene, start, end, kind, gene_type, tx=None, transcript_type=None, tag=""):
    name = symbols[gene] if gene < len(symbols) else "Excluded"
    attrs = f'gene_id "Gene{gene}"; gene_name "{name}"; gene_type "{gene_type}";'
    if tx:
        attrs += f' transcript_id "{tx}"; transcript_type "{transcript_type or gene_type}";'
    if tag:
        attrs += f' tag "{tag}";'
    strand = "+" if gene % 2 == 0 else "-"
    gtf.append(f"chr1\tfixture\t{kind}\t{start + 1}\t{end}\t.\t{strand}\t.\t{attrs}\n")


for gene in range(13):
    offset = 7000 * gene + 100
    kind = "processed_pseudogene" if gene == 12 else "protein_coding"
    feature(gene, offset, offset + 4000, "gene", kind)
    feature(gene, offset, offset + 4000, "transcript", kind, f"Tx{gene}")
    feature(gene, offset, offset + 900, "exon", kind, f"Tx{gene}")
    feature(gene, offset + 3000, offset + 4000, "exon", kind, f"Tx{gene}")

feature(0, 100, 9500, "transcript", "protein_coding", "ReadThrough", tag="readthrough_transcript")
feature(0, 100, 600, "exon", "protein_coding", "ReadThrough")
feature(0, 9200, 9500, "exon", "protein_coding", "ReadThrough")
(ROOT / "genes.gtf").write_text("".join(gtf))

seen = set()
barcodes_v3 = whitelist(4000, seen)
barcodes_v2 = whitelist(512, seen)
barcodes_v4 = whitelist(512, seen)
for kit, barcodes in [("v3", barcodes_v3), ("v2", barcodes_v2), ("v4", barcodes_v4)]:
    (ROOT / f"barcodes-{kit}.txt").write_text("\n".join(barcodes) + "\n")


def library(kit, name, keep, barcodes, partitions, expected, swap=False, antibody=False,
            short=False, five_prime=False, long_r1=False):
    reads = defaultdict(list)
    molecules = 0
    for i, barcode in enumerate(barcodes):
        if i < keep:
            genes = [(i % 3) * 3 + g for g in range(3)]
            depths = [45 + i % 7, 31, 25]
        else:
            genes = [0, 2]
            depths = [1 + i % 3, i % 2]
        for gene, count in zip(genes, depths):
            if i < keep and not (swap or antibody or short):
                expected.write(f"{name}\t{barcode}-1\tGene{gene}\t{count}\n")
            for j in range(count):
                offset = 7000 * gene + 100
                # Every third molecule comes from an intron.
                start = offset + (1100 if j % 3 == 0 else 50) + (j * 7 % 650)
                r2 = genome[start:start + 90]
                if gene % 2:
                    r2 = reverse(r2)
                if antibody:
                    r2 = bases(90)
                tail = ""
                if five_prime:
                    if long_r1:
                        tail = "AAAGAATATACCC" + r2[:45]
                    r2 = reverse(r2)
                umi = letters(257 * gene + j, 10 if kit == "v2" else 12) + tail
                reads[i % len(partitions)].append((barcode + umi, r2))
                if j % 9 == 0:
                    new = DNA[(DNA.index(barcode[0]) + 1) % 4]
                    reads[i % len(partitions)].append((new + barcode[1:] + umi, r2))
                molecules += 1
    for index, (run, lane) in enumerate(partitions):
        chosen = reads[index]
        RNG.shuffle(chosen)
        parent = ROOT / "fastq" / run
        parent.mkdir(exist_ok=True, parents=True)
        stem = f"{name}_S1_L{lane:03}"
        for mate in (0, 1):
            with (parent / f"{stem}_R{mate + 1}_001.fastq.gz").open("wb") as output:
                with gzip.GzipFile(fileobj=output, mode="wb", filename="", mtime=0) as file:
                    for i, pair in enumerate(chosen):
                        read = pair[1 - mate if swap else mate]
                        if short and mate == 1 and i + 1 == len(chosen):
                            file.write(f"@{molecules}_{i}\n{read}\n+\n".encode())
                        else:
                            file.write(f"@{molecules}_{i}\n{read}\n+\n{'I' * len(read)}\n".encode())


with (ROOT / "expected.tsv").open("w") as expected:
    expected.write("library\tbarcode\tgene\tmolecules\n")
    library("v3", "Lanes", 300, barcodes_v3[:3300], [("Run1/Demux/Project/Lanes", 1), ("Run1/Demux/Project/Lanes", 2)], expected)
    runs_barcodes = list(reversed(barcodes_v3[400:3700]))
    runs_barcodes[0] = barcodes_v3[0]  # A cell barcode shared across two independent libraries.
    library("v3", "Runs", 300, runs_barcodes, [("Run1/Demux/Project/Runs", 1), ("Run2/Demux/Project/Runs", 1)], expected)
    library("v2", "OldKit", 20, barcodes_v2[:96], [("Others", 1)], expected)
    library("v4", "NewKit", 20, barcodes_v4[:96], [("Others", 1)], expected)
    library("v3", "Swapped", 4, barcodes_v3[:15], [("Others", 1)], expected, swap=True)
    library("v3", "Antibody", 4, barcodes_v3[:15], [("Others", 1)], expected, antibody=True)
    library("v3", "Truncated", 4, barcodes_v3[:15], [("Others", 1)], expected, short=True)
    barcodes_v3_5p = whitelist(512, seen)
    (ROOT / "barcodes-v3-5p.txt").write_text("\n".join(barcodes_v3_5p) + "\n")
    library("v2", "FivePrimeShort", 20, barcodes_v2[:96], [("Others", 1)], expected, five_prime=True)
    library("v3-5p", "FivePrimeLong", 20, barcodes_v3_5p[:96], [("Others", 1)], expected, five_prime=True, long_r1=True)
    library("v3", "OtherOrganism", 4, barcodes_v3[:15], [("Others", 1)], expected, antibody=True)
