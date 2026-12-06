"""Numerical TSS score from ENCODE ATAC-seq v1.8.0 and metaseq 0.5.6."""

from itertools import accumulate


def score(bam, genes, read_length):
    # ENCODE uses Python 2 integer division, including for negative shifts.
    shift = -read_length // 2
    totals = [0.0] * 400
    chromosome_sizes = dict(zip(bam.references, bam.lengths))
    for chrom, first, last, strand in genes:
        start = max(0, first - 2000)
        stop = min(last + 2000, chromosome_sizes[chrom])
        size = stop - start
        changes = [0] * (size + 1)
        # metaseq passes the signed shift to both ends of the fetch window.
        for read in bam.fetch(chrom, max(0, start - shift), stop + shift):
            cursor = read.reference_start - start
            offset = -shift if read.is_reverse else shift
            # Match metaseq's BAM adapter, which advances through every CIGAR
            # operation and adds coverage for M blocks.
            for operation, length in read.cigartuples or ():
                if operation == 0:
                    left = max(0, cursor + offset)
                    right = min(size, cursor + offset + length)
                    if left < right:
                        changes[left] += 1
                        changes[right] -= 1
                cursor += length
        coverage = list(accumulate(changes))
        for index in range(400):
            # metaseq interpolates between equally spaced bases, then
            # reverses the negative-strand gene's profile.
            oriented = 399 - index if strand == "-" else index
            left, fraction = divmod(oriented * (size - 1), 399)
            totals[index] += (
                coverage[left] * (399 - fraction) + coverage[left + 1] * fraction
            ) / 399
    background = (sum(totals[:10]) + sum(totals[-10:])) / 20
    return max(totals) / background if background else None


def main():
    import json
    import sys
    from pathlib import Path

    import pysam

    bed, *requests = sys.argv[1:]
    with (sys.stdin if bed == "-" else open(bed)) as starts:
        genes = []
        for line in starts:
            if line.strip() and not line.startswith("#"):
                chrom, start, stop, _, _, strand = line.split()[:6]
                genes.append((chrom, int(start), int(stop), strand))
    for sample, read_length in zip(requests[::2], requests[1::2], strict=True):
        try:
            with pysam.AlignmentFile(sample, "rb") as bam:
                value = score(bam, genes, int(read_length))
            print(json.dumps([Path(sample).name, value]), flush=True)
        except (KeyError, OSError, ValueError) as error:
            print(f"{Path(sample).name}: {error}", file=sys.stderr)


if __name__ == "__main__":
    main()
