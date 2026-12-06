Bulk ATAC-seq phase 1 wording for approval

The brackets indicate values Sandhill fills in, such as a sample name, number, or folder. This list covers additional states and wording variants beyond the approved example text.

Your reads

• “Check the groups and replicates, then Confirm the Groups.”
• “Check the groups and replicates.”
• “Groups confirmed: [groups], one replicate each.”
• “Groups confirmed: [groups], [number] replicates each.”
• “Groups confirmed: [groups].”
• “One group of one. Find changed regions needs two or more replicates per group.”
• “The samples are fixed after finding peaks starts.”
• “Looking for a facility’s MD5 list beside the reads…”
• “[File] is beside the reads. Sandhill compares any matching files before the pipeline starts.”
• “[File] is beside the reads: Sandhill compares [number] files with it before the pipeline starts.”
• “Confirm a group and replicate for [sample].”
• “Give [sample] a positive whole number for its replicate.”
• The rail uses “mixed reads” for a study combining paired-end and single-end samples. The Reads column uses “Single” or “Single · [number] lanes”. The table’s accessibility labels include “Use all samples”, “Use [sample]”, “Group for [sample]” and “Replicate for [sample]”. The row menu uses “New name for [sample]” and “[Sample]’s files and name”.

Find the peaks review

• “Reading what Find the peaks needs on this server…”
• “Hide What Was Checked”
• “[Container]: not found.”
• “Find the peaks needs a container system on [server].”
• “Reference and BWA index”
• “The tools’ images, fetched by Docker the first time each tool runs: about [size] in Docker’s own store.”
• “[Pipeline and version] (commit [commit]), with nf-core’s defaults and narrow peaks: ready.” This variant appears when the pipeline is ready and Docker will fetch its images when the tools first run.
• “[Reference]: the genome and the annotation are prepared in [folder] before the pipeline starts.”
• “BWA index: kept.” If the run recorded only some of the index’s details, the kept line lists those it has.
• “Effective genome size: [number].” This variant appears when the size is available without a read-length-based lookup.
• The waiting time can end with “once [analysis]’s run has built the BWA index”, “once another analysis has built the BWA index” or “once the BWA index is kept”.

Find the peaks progress and handover

• “Preparing the reference for BWA”
• “BWA index: built.”
• “BWA index: kept for later runs.”
• “Waiting for the BWA index another analysis is building”
• “[Reference]: BWA index kept for later runs.”
• “[Reference]: BWA index built on [date] in [time], and kept for later runs.”
• “The tools’ images: [number] of [total].” This variant appears when byte sizes are unavailable.
• “Setting up: making sandhill-nextflow”
• “Setting up: waiting for the BWA index”
• “Finding peaks: [completed] of [total] samples done”
• “Found peaks in one sample in [time].” This variant appears when a sample count was unavailable for the handover.
• “counted in the samples kept.” The handover uses this ending after samples are left out.
• “[Sample] is missing from the region counts.”
• “Each sample’s track and the narrow peaks, in results/pipeline/bwa: [size], for a genome browser.” This variant appears after continuing without group tracks.

Read quality

• The single-end note begins “[Sample] is single-end”, “[Samples] are single-end” or “Every sample is single-end”, followed by “with one end of each fragment there are no fragment sizes.” When measurements are missing it adds “Where ataqv has no measurement for [measurements], the table shows —.” The measurements can be mitochondrial share or nonduplicates. For mixed studies it adds “The fragment-size figure draws paired-end samples only.”
• “TSS enrichment follows ENCODE’s ATAC-seq pipeline v1.8.0 and uses filtered, deduplicated alignments.”
• “Median usable reads”
• “Usable reads (millions)” and “Usable reads or fragments (millions)”
• The figure axes read “Fragment length (bases)”, “Fragments (scaled)”, “Distance from the gene start”, “Mean signal (reads per million)”, “Usable fragments (millions)” and “Fragments in consensus regions (%)”.
• “Fragment sizes need paired-end reads.”
• “Fragment sizes are unavailable.”
• “Signal around gene starts is unavailable.”
• “Usable fragments are unavailable.”
• “FRiP is unavailable.”
• “FRiP needs two or more samples with peaks.”
• “The steps after Read quality need two or more samples with peaks.”
• “Needs two or more samples with peaks.” This appears when hovering over a later step.
• “The pipeline stopped before finding peaks in every sample.”
• The mouse TSS note says “above 15 for mouse (under 10 is concerning)”. The corresponding check identifies “ENCODE’s mm10 bands, proposed for GRCm39”.
• The opening sentence uses “reads” for a single-end study and “reads or read pairs” for a mixed study.
• Passing marks can say “in [number] measured samples” or “in the other [number] samples” and use the singular “sample” when there is one. The usable count says “at or above ENCODE’s 25 million per replicate” and uses reads, fragments, or reads or fragments as measured.
• “Peaks: [range] in the other samples, at least a third of the median.”
• “[Sample]: [number] million usable [reads or fragments]. ENCODE’s target is 25 million per replicate.” This is a plain note from 10 million up to the target.
• “[Sample]: [number] million usable [reads or fragments]. This is below Sandhill’s warning line of 10 million.”
• “[Sample]: [percent] aligned. ENCODE says above 95% is ideal and above 80% may be acceptable.”
• “[Sample]: [percent] of autosomal reads are nonduplicates. The ENCODE library-complexity bands are above 90%, 70–90%, and below 70%. This is a stand-in for ENCODE’s NRF.”
• “[Sample]: Sandhill’s fragment-size check did not find both features. ENCODE expects a peak under 100 bases and a bump from 147 to 294 bases.”
• “[Sample]: TSS enrichment is [score]. [Reference bands] are below [low], [low]–[high], and above [high].”
• “[Sample]: [percent] of fragments counted were in consensus regions. ENCODE’s peak benchmark is above 30%, with above 20% acceptable.”
• “[Sample]: [number] peaks, fewer than a third of the study median ([median]).”
• “[Sample]: [percent] are high-quality autosomal alignments. Check the organism, duplicate and mitochondrial shares.”

Leaving a sample out of finished counts

• “Leave out [sample]?”
• “Its column leaves the region counts. The regions stay as found.”
• “Left out of the region counts after finding peaks.”
• If Sandhill can’t make the change, the possible messages are “Find the peaks is missing from this analysis.”, “There are no region counts to change.”, “Choose a sample from the region counts.”, “Keep at least one sample in the region counts.”, “The region counts have moved.”, “The region counts are empty.”, “The region counts columns have changed.”, “A region counts row has the wrong number of columns.” and “Couldn't restore the original region counts: [error]. They are in [folder].”
