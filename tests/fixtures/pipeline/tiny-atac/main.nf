// Shell tasks for the ATAC runner's real-Nextflow check.
// The tasks use names from nf-core/atacseq and write only placeholders.

process BWA_INDEX {
    tag 'GRCh38'
    cpus 64
    memory '500 GB'
    output:
    path 'index.txt'
    script:
    """
    echo index > index.txt
    """
}

process MACS3_CALLPEAK {
    tag 'Control_arm_REP1'
    input:
    path index
    output:
    path 'peaks.txt'
    script:
    """
    echo peaks > peaks.txt
    """
}

workflow NFCORE_ATACSEQ {
    main:
    BWA_INDEX()
    MACS3_CALLPEAK(BWA_INDEX.out)
}

workflow {
    NFCORE_ATACSEQ()
}
