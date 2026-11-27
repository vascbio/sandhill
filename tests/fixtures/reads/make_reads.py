#!/usr/bin/env python3
"""Rebuild the six synthetic FASTQs from the checked-in GENCODE fragments.

Optional --gencode TRANSCRIPTS GTF recreates the small reference from
verified GENCODE human 50 downloads. Ordinary fixture generation needs no
network or genome. The input to Salmon is a slice of each transcript,
while each FASTQ record is a simulated fragment of that slice.
"""

import argparse
from collections import Counter
import gzip
import io
import random
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parent
DNA = str.maketrans("ACGT", "TGCA")


def fasta(lines):
    header = None
    chunks = []
    for line in lines:
        if line.startswith(">"):
            if header is not None:
                yield header, "".join(chunks)
            header, chunks = line[1:].strip(), []
        else:
            chunks.append(line.strip().upper())
    if header is not None:
        yield header, "".join(chunks)


def reference(transcripts, gtf):
    candidates = {}
    with gzip.open(gtf, "rt") as annotation:
        for row in annotation:
            fields = row.rstrip().split("\t")
            if len(fields) != 9 or fields[0] != "chr19" or fields[2] != "transcript":
                continue
            if int(fields[3]) < 2_000_000 or int(fields[4]) > 6_000_000:
                continue
            labels = dict(re.findall(r'(\w+) "([^"]+)"', fields[8]))
            if labels.get("transcript_type") == "protein_coding":
                candidates[labels["transcript_id"]] = (fields[:8], labels)
    genes, words = set(), set()
    with (ROOT / "transcripts.fa").open("w") as out, (ROOT / "annotation.gtf").open("w") as anno:
        with gzip.open(transcripts, "rt") as data:
            for header, sequence in fasta(data):
                tx = header.split("|")[0]
                if tx not in candidates:
                    continue
                fields, labels = candidates[tx]
                gene = labels["gene_id"]
                fragment = sequence[120:840]
                if gene in genes or len(fragment) != 720 or set(fragment) - set("ACGT"):
                    continue
                kmers = {fragment[i:i + 31] for i in range(len(fragment) - 30)}
                if kmers & words:
                    continue
                words.update(kmers)
                words.update(word.translate(DNA)[::-1] for word in kmers)
                genes.add(gene)
                out.write(f">{tx}|{gene}\n{fragment}\n")
                attributes = " ".join(
                    f'{key} "{labels[key]}";'
                    for key in ("gene_id", "transcript_id", "gene_name", "gene_type")
                )
                anno.write("\t".join(fields + [attributes]) + "\n")
                if len(genes) == 36:
                    break
    assert len(genes) == 36


def fastq_out(name):
    path = ROOT / "fastq" / f"{name}.fastq.gz"
    return io.TextIOWrapper(gzip.GzipFile(path, "wb", mtime=0), encoding="ascii")


def make_reads():
    with (ROOT / "transcripts.fa").open() as source:
        genes = [(header.split("|")[1], sequence) for header, sequence in fasta(source)]
    (ROOT / "fastq").mkdir(exist_ok=True)
    names, totals = [], []
    for condition in ("control", "treated"):
        for replicate in range(1, 4):
            name = f"{condition}{replicate}"
            names.append(name)
            rng = random.Random(f"Sandhill:{name}")
            fragments = []
            weights = Counter()
            for i, (gene, sequence) in enumerate(genes):
                count = 30 + (i * 17) % 47 + rng.randint(-8, 8)
                if i < 2 and condition == "treated":
                    count += 235
                weights[gene] = count
                for _ in range(count):
                    length = rng.randint(180, 260)
                    start = rng.randrange(len(sequence) - length)
                    fragments.append((sequence[start:start + 85], sequence[start + length - 85:start + length].translate(DNA)[::-1]))
            totals.append(weights)
            rng.shuffle(fragments)
            if name == "treated3":
                with fastq_out(name) as read:
                    for i, (r1, _) in enumerate(fragments):
                        read.write(f"@{name}:{i}\n{r1}\n+\n{'I' * len(r1)}\n")
                continue
            lanes = 2 if name == "control1" else 1
            for lane in range(1, lanes + 1):
                stem = f"{name}_S{replicate}_L{lane:03d}"
                with fastq_out(f"{stem}_R1_001") as first, fastq_out(f"{stem}_R2_001") as second:
                    for i, (r1, r2) in enumerate(fragments[lane - 1::lanes]):
                        first.write(f"@{name}:{i}/1\n{r1}\n+\n{'I' * len(r1)}\n")
                        second.write(f"@{name}:{i}/2\n{r2}\n+\n{'I' * len(r2)}\n")
    with (ROOT / "expected.tsv").open("w") as truth:
        truth.write("\t".join(["gene_id"] + names) + "\n")
        for gene, _ in genes:
            truth.write("\t".join([gene] + [str(sample[gene]) for sample in totals]) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gencode", nargs=2, metavar=("TRANSCRIPTS", "GTF"))
    args = parser.parse_args()
    if args.gencode:
        reference(*args.gencode)
    make_reads()
