//! The additional reference files used by nf-core/atacseq.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{BufRead, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use flate2::{Compression, write::GzEncoder};
use sandhill_proto::{AtacReferenceFile, ReadsOrganism, ReadsReferenceOrigin};

use super::{annotation, pipeline};

const NOTICE: &[u8] = include_bytes!("../../../../assets/quick/atac/NOTICE");
const HUMAN_EXCLUSION: Asset = Asset {
    name: "ENCFF356LFX.bed.gz",
    label: "Problem regions",
    source: "https://www.encodeproject.org/files/ENCFF356LFX/",
    sha: "a9d086ce90ca67f933b29adfbff56ea768bbce2ec4b0d51e2d405e5a1d61bb56",
    data: include_bytes!("../../../../assets/quick/atac/ENCFF356LFX.bed.gz"),
};
const HUMAN_TSS: Asset = Asset {
    name: "ENCFF766FGL.bed.gz",
    label: "Gene starts",
    source: "https://www.encodeproject.org/files/ENCFF766FGL/",
    sha: "ae13dedbcb5141d9737a5e03db9ac781ef1d8dfa5fe8e7666f5a1714d506fc29",
    data: include_bytes!("../../../../assets/quick/atac/ENCFF766FGL.bed.gz"),
};
const MOUSE_EXCLUSION: Asset = Asset {
    name: "mm39.excluderanges.bed",
    label: "Problem regions",
    source: "https://doi.org/10.5281/zenodo.21480958",
    sha: "e99780e16993635b870ba26ebacee44ec2821bcc3565b90e173b8553c884878f",
    data: include_bytes!("../../../../assets/quick/atac/mm39.excluderanges.bed"),
};

/// The CUT&RUN suspect lists nf-core/cutandrun bundles (Nordin and others
/// 2023, CC BY 4.0; plan section 6, Q980), the chr-named hg38 copy.
const HUMAN_SUSPECTS: Asset = Asset {
    name: "cutrun-suspects-hg38.bed",
    label: "Problem regions",
    source: "https://doi.org/10.1186/s13059-023-03027-3",
    sha: "ded7ead4bb9e8d04ab5a4fe39b5ce5fad7bfd128a649796b45a6991e26c58f80",
    data: include_bytes!("../../../../assets/quick/cutandrun/cutrun-suspects-hg38.bed"),
};
const MOUSE_SUSPECTS: Asset = Asset {
    name: "cutrun-suspects-mm39.bed",
    label: "Problem regions",
    source: "https://doi.org/10.1186/s13059-023-03027-3",
    sha: "74882e035c8333b7a3d8258c060ed1969d07e64f6c0fc39dc7d502ec26d776e6",
    data: include_bytes!("../../../../assets/quick/cutandrun/cutrun-suspects-mm39.bed"),
};
const CUT_NOTICE: &[u8] = include_bytes!("../../../../assets/quick/cutandrun/NOTICE");

/// Which pipeline's folder of reference files: nf-core/atacseq's, nf-core/
/// chipseq's or nf-core/cutandrun's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::quick::reads) enum Flavor {
    Atac,
    Chip,
    Cut,
}

impl Flavor {
    fn folder(self) -> &'static str {
        match self {
            Self::Atac => "atacseq",
            Self::Chip => "chipseq",
            Self::Cut => "cutandrun",
        }
    }
}

struct Asset {
    name: &'static str,
    label: &'static str,
    source: &'static str,
    sha: &'static str,
    data: &'static [u8],
}

pub(in crate::quick::reads) const GTF: &str = "Filtered annotation";
pub(in crate::quick::reads) const EXCLUSION: &str = "Problem regions";
pub(in crate::quick::reads) const TSS: &str = "Gene starts";
/// A CUT&RUN or CUT&Tag spike-in's genome and its Bowtie2 index.
pub(in crate::quick::reads) const SPIKE_GENOME: &str = "Spike-in genome";
pub(in crate::quick::reads) const SPIKE_INDEX: &str = "Spike-in index";

fn assembly(sources: &pipeline::Sources) -> Option<ReadsOrganism> {
    (sources.reference.reference.origin == ReadsReferenceOrigin::Gencode)
        .then_some(sources.reference.reference.organism)
}

fn bundled(sources: &pipeline::Sources) -> &'static [Asset] {
    match assembly(sources) {
        Some(ReadsOrganism::Human) => &[HUMAN_EXCLUSION, HUMAN_TSS],
        Some(ReadsOrganism::Mouse) => &[MOUSE_EXCLUSION],
        _ => &[],
    }
}

/// The problem regions a flavour cuts to the genome: ENCODE's or
/// excluderanges' for ChIP-seq, the CUT&RUN suspect list for CUT&RUN and
/// CUT&Tag.
fn exclusion(sources: &pipeline::Sources, flavor: Flavor) -> Option<&'static Asset> {
    match flavor {
        Flavor::Cut => match assembly(sources) {
            Some(ReadsOrganism::Human) => Some(&HUMAN_SUSPECTS),
            Some(ReadsOrganism::Mouse) => Some(&MOUSE_SUSPECTS),
            _ => None,
        },
        _ => bundled(sources)
            .iter()
            .find(|asset| asset.label == EXCLUSION),
    }
}

pub(in crate::quick::reads) fn mito(sources: &pipeline::Sources) -> Option<String> {
    match assembly(sources) {
        Some(ReadsOrganism::Human | ReadsOrganism::Mouse) => Some("chrM".into()),
        _ => None,
    }
}

/// deepTools' k-mer genome sizes, choosing the greatest supported read
/// length up to the shortest read measured. Compute non-N bases for Others.
pub(in crate::quick::reads) fn effective_size(
    sources: &pipeline::Sources,
    read_length: u32,
) -> Option<u64> {
    let (human, mouse) = match sandhill_proto::deeptools_read_length(read_length) {
        250 => (2_919_128_283, 2_538_633_971),
        200 => (2_909_040_054, 2_521_902_382),
        150 => (2_884_242_992, 2_495_461_690),
        100 => (2_820_945_813, 2_468_088_461),
        75 => (2_765_133_945, 2_410_055_689),
        _ => (2_708_135_512, 2_309_746_861),
    };
    match assembly(sources) {
        Some(ReadsOrganism::Human) => Some(human),
        Some(ReadsOrganism::Mouse) => Some(mouse),
        _ => None,
    }
}

pub(in crate::quick::reads) fn files(sources: &pipeline::Sources) -> Vec<AtacReferenceFile> {
    let folder = sources.release.join("atacseq");
    let mut files = vec![derived(
        GTF,
        &folder.join("genes.on_assembly.gtf.gz"),
        &sources.annotation.name,
    )];
    for asset in bundled(sources) {
        let path = folder.join(asset.name);
        files.push(AtacReferenceFile {
            label: asset.label.into(),
            path: path.to_string_lossy().into_owned(),
            source: asset.source.into(),
            sha256: Some(asset.sha.into()),
            bytes: Some(asset.data.len() as u64),
            ready: fs::read(&path).is_ok_and(|bytes| bytes == asset.data),
        });
    }
    if assembly(sources) == Some(ReadsOrganism::Mouse) {
        files.push(derived(
            TSS,
            &folder.join("gene_starts.bed"),
            "One start per protein-coding GENCODE gene",
        ));
    }
    files
}

fn derived(label: &str, path: &Path, source: &str) -> AtacReferenceFile {
    let meta = path
        .symlink_metadata()
        .ok()
        .filter(|meta| meta.is_file() && meta.len() > 0);
    AtacReferenceFile {
        label: label.into(),
        path: path.to_string_lossy().into_owned(),
        source: source.into(),
        sha256: None,
        bytes: meta.as_ref().map(fs::Metadata::len),
        ready: meta.is_some(),
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Prepared {
    genome: (String, String, Option<String>),
    annotation: (String, String, Option<String>),
    non_n: u64,
    mito_name: Option<String>,
}

/// nf-core/chipseq's: the annotation filtered to the genome's own
/// sequences and the problem regions cut to them, in the release's
/// `chipseq` folder. nf-core/chipseq stops when the list names a sequence
/// the genome hasn't (found in phase 0, `docs/design/chip-cut-plan.md`).
pub(in crate::quick::reads) fn chip_files(sources: &pipeline::Sources) -> Vec<AtacReferenceFile> {
    cut_to_genome_files(sources, Flavor::Chip)
}

/// nf-core/cutandrun's: the annotation filtered and the CUT&RUN suspect
/// list cut to the genome's own sequences, in the release's `cutandrun`
/// folder.
pub(in crate::quick::reads) fn cut_files(sources: &pipeline::Sources) -> Vec<AtacReferenceFile> {
    cut_to_genome_files(sources, Flavor::Cut)
}

fn cut_to_genome_files(sources: &pipeline::Sources, flavor: Flavor) -> Vec<AtacReferenceFile> {
    let folder = sources.release.join(flavor.folder());
    let mut files = vec![derived(
        GTF,
        &folder.join("genes.on_assembly.gtf.gz"),
        &sources.annotation.name,
    )];
    if let Some(asset) = exclusion(sources, flavor) {
        files.push(derived(
            EXCLUSION,
            &folder.join(cut_name(asset.name)),
            asset.source,
        ));
    }
    files
}

/// `ENCFF356LFX.bed.gz` → `ENCFF356LFX.on_assembly.bed.gz`.
fn cut_name(name: &str) -> String {
    let stem = name
        .strip_suffix(".bed.gz")
        .or_else(|| name.strip_suffix(".bed"))
        .unwrap_or(name);
    format!("{stem}.on_assembly.bed.gz")
}

/// The problem regions on the genome's own sequences only.
fn cut_regions(data: &[u8], target: &Path, contigs: &HashSet<String>) -> Result<()> {
    let text: Box<dyn std::io::Read> = if data.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::MultiGzDecoder::new(data))
    } else {
        Box::new(data)
    };
    let mut kept = Vec::new();
    {
        let mut writer = GzEncoder::new(&mut kept, Compression::fast());
        for line in std::io::BufReader::new(text).lines() {
            let line = line?;
            let chr = line.split('\t').next().unwrap_or_default();
            if line.is_empty() || line.starts_with('#') || contigs.contains(chr) {
                writeln!(writer, "{line}")?;
            }
        }
        writer.finish()?;
    }
    crate::files::write_atomic(target, &kept)
}

pub(in crate::quick::reads) fn prepare(
    sources: &pipeline::Sources,
    check: &dyn Fn() -> Result<()>,
) -> Result<(Vec<AtacReferenceFile>, u64, Option<String>)> {
    prepare_in(sources, check, Flavor::Atac)
}

/// nf-core/chipseq's or nf-core/cutandrun's reference files, and the
/// genome's bases that aren't N.
pub(in crate::quick::reads) fn prepare_chip(
    sources: &pipeline::Sources,
    check: &dyn Fn() -> Result<()>,
    flavor: Flavor,
) -> Result<(Vec<AtacReferenceFile>, u64)> {
    let (files, non_n, _) = prepare_in(sources, check, flavor)?;
    Ok((files, non_n))
}

fn prepare_in(
    sources: &pipeline::Sources,
    check: &dyn Fn() -> Result<()>,
    flavor: Flavor,
) -> Result<(Vec<AtacReferenceFile>, u64, Option<String>)> {
    let chip = flavor != Flavor::Atac;
    let list = |sources: &pipeline::Sources| {
        if chip {
            cut_to_genome_files(sources, flavor)
        } else {
            files(sources)
        }
    };
    pipeline::with_release_lock(&sources.release, check, || {
        let folder = sources.release.join(flavor.folder());
        if !folder.exists() {
            fs::create_dir(&folder)?;
        }
        ensure!(
            folder.symlink_metadata()?.is_dir(),
            "Sandhill's ATAC reference folder has moved."
        );
        let file_key = |file: &sandhill_proto::ReadsReferenceFile| {
            (file.name.clone(), file.md5.clone(), file.sha256.clone())
        };
        let genome = file_key(&sources.genome);
        let annotation = file_key(&sources.annotation);
        let receipt = folder.join("reference.json");
        let previous = fs::read(&receipt)
            .ok()
            .and_then(|data| serde_json::from_slice::<Prepared>(&data).ok());
        let current = list(sources);
        let derived_ready = current
            .iter()
            .filter(|file| file.sha256.is_none())
            .all(|file| file.ready);
        let prepared = if let Some(previous) = previous
            .filter(|old| old.genome == genome && old.annotation == annotation && derived_ready)
        {
            previous
        } else {
            let use_genome_size = effective_size(sources, 50).is_none();
            let mut contigs = HashSet::new();
            let mut non_n = 0_u64;
            annotation::fasta(
                &sources.genome_path(),
                use_genome_size,
                check,
                |id, _, bases| {
                    contigs.insert(id.to_owned());
                    for chunk in bases.chunks(4 * 1024 * 1024) {
                        check()?;
                        non_n += chunk
                            .iter()
                            .filter(|base| !base.eq_ignore_ascii_case(&b'N'))
                            .count() as u64;
                    }
                    Ok(())
                },
            )?;
            let mito_name = mito(sources).or_else(|| {
                ["chrM", "MT", "chrMT", "M"]
                    .into_iter()
                    .find(|name| contigs.contains(*name))
                    .map(str::to_owned)
            });
            let gtf = folder.join("genes.on_assembly.gtf.gz");
            let mouse_tss = !chip && assembly(sources) == Some(ReadsOrganism::Mouse);
            filter_gtf(&sources.annotation_path(), &gtf, mouse_tss, &contigs, check)?;
            if chip && let Some(asset) = exclusion(sources, flavor) {
                cut_regions(asset.data, &folder.join(cut_name(asset.name)), &contigs)?;
            }
            let prepared = Prepared {
                genome,
                annotation,
                non_n,
                mito_name,
            };
            crate::files::write_atomic(&receipt, &serde_json::to_vec(&prepared)?)?;
            prepared
        };
        for asset in bundled(sources).iter().filter(|_| !chip) {
            let path = folder.join(asset.name);
            if !fs::read(&path).is_ok_and(|bytes| bytes == asset.data) {
                crate::files::write_atomic(&path, asset.data)?;
            }
        }
        if flavor == Flavor::Cut {
            if exclusion(sources, flavor).is_some() {
                crate::files::write_atomic(&folder.join("NOTICE"), CUT_NOTICE)?;
            }
        } else if !bundled(sources).is_empty() {
            crate::files::write_atomic(&folder.join("NOTICE"), NOTICE)?;
        }
        let mut used = list(sources);
        for file in used.iter_mut().filter(|file| file.sha256.is_none()) {
            file.sha256 = Some(crate::quick::guided::file_sha256(Path::new(&file.path))?);
        }
        Ok((used, prepared.non_n, prepared.mito_name))
    })
}

fn filter_gtf(
    source: &Path,
    target: &Path,
    tss: bool,
    contigs: &HashSet<String>,
    check: &dyn Fn() -> Result<()>,
) -> Result<()> {
    let folder = target
        .parent()
        .context("The filtered annotation has no folder.")?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    let mut starts = BTreeSet::new();
    let mut kept = 0;
    {
        let mut writer = GzEncoder::new(BufWriter::new(file.as_file_mut()), Compression::fast());
        for (index, line) in annotation::text(source)?.lines().enumerate() {
            if index % 4096 == 0 {
                check()?;
            }
            let line = line?;
            if line.is_empty() || line.starts_with('#') {
                writeln!(writer, "{line}")?;
                continue;
            }
            let mut fields = line.splitn(9, '\t');
            let [chr, _, feature, start, end, _, strand, _, attrs] =
                std::array::from_fn(|_| fields.next().unwrap_or_default());
            ensure!(
                !attrs.is_empty(),
                "The GTF needs nine columns at line {}.",
                index + 1
            );
            if !contigs.contains(chr) {
                continue;
            }
            kept += 1;
            writeln!(writer, "{line}")?;
            if tss
                && feature == "gene"
                && annotation::attribute(attrs, "gene_type") == Some("protein_coding")
            {
                let pos: u64 = if strand == "-" { end } else { start }.parse()?;
                if pos > 0 && matches!(strand, "+" | "-") {
                    starts.insert((chr.to_owned(), pos, strand.to_owned()));
                }
            }
        }
        writer.finish()?.flush()?;
    }
    ensure!(
        kept > 0,
        "The annotation has no entries on the genome's sequences."
    );
    file.persist(target)?;
    if tss {
        ensure!(
            !starts.is_empty(),
            "The annotation has no protein-coding gene starts."
        );
        let mut data = Vec::new();
        for (chr, pos, strand) in starts {
            writeln!(data, "{chr}\t{}\t{pos}\t{chr}:{pos}\t0\t{strand}", pos - 1)?;
        }
        crate::files::write_atomic(&folder.join("gene_starts.bed"), &data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_files_match_the_notice_and_grch38_chromosome_names() {
        let folder = crate::quick::test_common::tempdir().unwrap();
        let notice = std::str::from_utf8(NOTICE).unwrap();
        // Names of the nuclear chromosomes in GENCODE's GRCh38 assembly.
        let expected: BTreeSet<_> = (1..=22)
            .map(|chr| format!("chr{chr}"))
            .chain(["chrX".into(), "chrY".into()])
            .collect();
        for asset in [HUMAN_EXCLUSION, HUMAN_TSS] {
            let path = folder.path().join(asset.name);
            fs::write(&path, asset.data).unwrap();
            let sha = crate::quick::guided::file_sha256(&path).unwrap();
            assert_eq!(sha, asset.sha);
            assert!(notice.contains(&sha));
            let chromosomes: BTreeSet<_> = annotation::text(&path)
                .unwrap()
                .lines()
                .map(|line| line.unwrap().split_once('\t').unwrap().0.to_owned())
                .collect();
            assert_eq!(chromosomes, expected, "{}", asset.name);
        }
    }
}
