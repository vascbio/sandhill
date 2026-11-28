// A tiny pipeline of Sandhill's own for its checks: plain shell steps,
// named, nested and tagged like nf-core/rnaseq's, seconds long, no
// containers. It reads nf-core's sample sheet and writes the files
// Sandhill reads from nf-core's results.

params.input = null
params.outdir = null
params.save_reference = false
params.star_index = null
params.align_seconds = 2
params.fail_sample = ''

process FQ_LINT {
    tag "${meta.id}"
    input:
    tuple val(meta), path(reads)
    output:
    tuple val(meta), path("${meta.id}.fq_lint.txt")
    script:
    """
    sleep 1
    if [ "${meta.id}" = "${params.fail_sample}" ]; then echo "error: truncated record" >&2; exit 1; fi
    echo ok > ${meta.id}.fq_lint.txt
    """
}

process TRIMGALORE {
    tag "${meta.id}"
    publishDir "${params.outdir}/trimgalore", mode: 'copy'
    input:
    tuple val(meta), path(lint)
    output:
    tuple val(meta), path("${meta.id}_2.fastq.gz_trimming_report.txt")
    script:
    """
    sleep 1
    printf '2000 sequences processed in total\\nNumber of sequence pairs removed because at least one read was shorter than the length cutoff (20 bp): 10 (0.50%%)\\n' > ${meta.id}_2.fastq.gz_trimming_report.txt
    """
}

process STAR_GENOMEGENERATE {
    tag "genome.fa"
    publishDir "${params.outdir}/genome/index", mode: 'copy'
    output:
    path("star")
    script:
    """
    sleep 1
    mkdir star
    echo index > star/SA
    echo parameters > star/genomeParameters.txt
    """
}

process STAR_ALIGN {
    tag "${meta.id}"
    label 'process_high'
    // As greedy as nf-core's process_high and more: the limits file caps it.
    cpus 64
    memory '500 GB'
    publishDir "${params.outdir}/star_salmon/log", mode: 'copy', pattern: '*.Log.final.out'
    input:
    tuple val(meta), path(report)
    path(index)
    output:
    tuple val(meta), path("${meta.id}.Log.final.out")
    script:
    """
    sleep ${params.align_seconds}
    printf '                          Number of input reads |\\t1990\\n                   Uniquely mapped reads %% |\\t91.50%%\\n        %% of reads mapped to multiple loci |\\t3.10%%\\n' > ${meta.id}.Log.final.out
    """
}

process SALMON_QUANT {
    tag "${meta.id}"
    publishDir "${params.outdir}/star_salmon", mode: 'copy'
    input:
    tuple val(meta), path(log)
    output:
    tuple val(meta), path("${meta.id}")
    script:
    """
    mkdir -p ${meta.id}/aux_info
    printf 'Name\\tLength\\tEffectiveLength\\tTPM\\tNumReads\\nT1\\t100\\t100\\t1\\t10.5\\n' > ${meta.id}/quant.sf
    echo '{"num_processed": 1990, "num_mapped": 1800, "percent_mapped": 90.4, "library_types": ["ISR"]}' > ${meta.id}/aux_info/meta_info.json
    """
}

process PICARD_MARKDUPLICATES {
    tag "${meta.id}"
    publishDir "${params.outdir}/star_salmon", mode: 'copy'
    input:
    tuple val(meta), path(quant)
    output:
    tuple val(meta), path("${meta.id}.markdup.sorted.bam")
    script:
    """
    echo bam > ${meta.id}.markdup.sorted.bam
    """
}

process QUALIMAP_RNASEQ {
    tag "${meta.id}"
    input:
    tuple val(meta), path(bam)
    output:
    tuple val(meta), path("done.txt")
    script:
    """
    echo done > done.txt
    """
}

process RSEQC_READDISTRIBUTION {
    tag "${meta.id}"
    input:
    tuple val(meta), path(bam)
    output:
    tuple val(meta), path("done.txt")
    script:
    """
    echo done > done.txt
    """
}

process TXIMETA_TXIMPORT {
    publishDir "${params.outdir}/star_salmon", mode: 'copy'
    input:
    val(names)
    output:
    path("salmon.merged.gene_counts_length_scaled.tsv")
    script:
    // sort(false) makes a sorted copy: the list is shared with MULTIQC.
    def header = (['gene_id', 'gene_name'] + names.sort(false)).join('\\t')
    def row = (['ENSG1.1', 'TP53'] + names.collect { '10.5' }).join('\\t')
    """
    printf '${header}\\n${row}\\n' > salmon.merged.gene_counts_length_scaled.tsv
    """
}

process MULTIQC {
    publishDir "${params.outdir}/multiqc/star_salmon", mode: 'copy'
    input:
    val(names)
    output:
    path("multiqc_report.html")
    script:
    """
    echo '<html></html>' > multiqc_report.html
    """
}

workflow ALIGN_STAR {
    take:
    trimmed
    index
    main:
    STAR_ALIGN(trimmed, index)
    emit:
    logs = STAR_ALIGN.out
}

workflow QUANTIFY_BAM_SALMON {
    take:
    logs
    main:
    SALMON_QUANT(logs)
    emit:
    quant = SALMON_QUANT.out
}

workflow RNASEQ {
    def rows = channel.fromPath(params.input)
        .splitCsv(header: true)
        .map { row -> [row.sample, file(row.fastq_1)] }
        .groupTuple()
        .map { name, files -> [[id: name], files] }
    def index = params.star_index ? channel.value(file(params.star_index)) : STAR_GENOMEGENERATE()
    FQ_LINT(rows)
    TRIMGALORE(FQ_LINT.out)
    ALIGN_STAR(TRIMGALORE.out, index)
    QUANTIFY_BAM_SALMON(ALIGN_STAR.out.logs)
    PICARD_MARKDUPLICATES(QUANTIFY_BAM_SALMON.out.quant)
    QUALIMAP_RNASEQ(PICARD_MARKDUPLICATES.out)
    RSEQC_READDISTRIBUTION(PICARD_MARKDUPLICATES.out)
    def names = QUANTIFY_BAM_SALMON.out.quant.map { meta, dir -> meta.id }.collect()
    TXIMETA_TXIMPORT(names)
    MULTIQC(names)
}

workflow NFCORE_RNASEQ {
    RNASEQ()
}

workflow {
    NFCORE_RNASEQ()
}
