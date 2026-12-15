//! GEO over local HTTP (real NCBI excerpts), and opt-in real GEO.

mod common;
#[path = "geo/python_guide.rs"]
mod python_guide;

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{
    CANCELLED_ERROR, Call, GEO_SOURCE_NAME, GEO_SYMBOL_COLUMN, GEO_TITLE_GROUP, GeneIds,
    GeoAuthorChoice, GeoAuthorFile, GeoAuthorMatch, GeoAuthorPreview, GeoAuthorVerdict,
    GeoAvailability, GeoCountSource, GeoKind, GeoMatchMethod, GeoProgress, GeoSample, GeoStage,
    GeoStudy, GuidedAnalysis, GuidedInput, GuidedInputRole, GuidedInputsStatus, GuidedKind,
    GuidedLanguage, GuidedReportWritten, Known, QuickCard, QuickComparison, QuickCutoffs,
    QuickDeBatch, QuickDeContrast, QuickDeDesign, QuickDeMethod, QuickDeOutput, QuickDeSettings,
    QuickFactor, QuickRequest, QuickResult, QuickSettings, QuickTableKind, QuickValues,
    SessionInfo, TrustedFolder, geo_group_names,
};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::sync::Notify;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, timeout};

const ACCESSION: &str = "GSE159851";
const GENOME: &str = "GRCh38.p13";
const GROUP: &str = "tissue source";
const GBM: &str = "GBM IDH1 wt resection";
const CONTROL: &str = "autopsy";
const BRAIN_CONTROL: &str = "brain control";
const GLIOBLASTOMA: &str = "glioblastoma multiforme";
const METASTASIS: &str = "brain adenocarcinoma metastasis";
const BIOSAMPLE: &str = include_str!("fixtures/geo/GSE159851.biosample.xml");
const READY_BIOSAMPLE_IDS: &str = concat!(
    "SAMN16516688,SAMN16516689,SAMN16516690,SAMN16516691,SAMN16516692,",
    "SAMN16516694,SAMN16516695,SAMN16516696,SAMN16516697,",
    "SAMN16516713,SAMN16516714,SAMN16516718,SAMN16516719",
);
const KEPT_BIOSAMPLE_IDS: &str =
    "SAMN16516689,SAMN16516690,SAMN16516691,SAMN16516695,SAMN16516696,SAMN16516697";
const KEPT: [&str; 6] = [
    "GSM4848463",
    "GSM4848464",
    "GSM4848465",
    "GSM4848469",
    "GSM4848470",
    "GSM4848471",
];
const TITLES: [&str; 6] = [
    "GBM_3",
    "GBM_8",
    "GBM_9",
    "control_11",
    "control_12",
    "control_14",
];
const COUNTS: &str = include_str!("fixtures/geo/GSE159851.counts.tsv");
const ANNOTATION: &str = include_str!("fixtures/geo/Human.GRCh38.p13.annot.tsv");
const COUNTS_FILE: &str = "GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz";
const COUNTS_URL: &str = "/geo/rnaseq_counts/GSE159nnn/GSE159851_raw_counts_GRCh38.p13_NCBI.tsv.gz";
const ANNOTATION_URL: &str = "/geo/rnaseq_counts/annot/Human.GRCh38.p13.annot.tsv.gz";
const MATRIX_URL: &str = "/geo/series/GSE159nnn/GSE159851/matrix/GSE159851_series_matrix.txt.gz";

// A made-up study for the opt-in mouse checks. GeneID 20671 is the
// known Sox17 ID used to check the installed organism package.
const MOUSE_ACCESSION: &str = "GSE999883";
const MOUSE_GENOME: &str = "GRCm38.p6";
const MOUSE_COUNTS: &str = "\
GeneID\tGSM9998831\tGSM9998832\tGSM9998833\tGSM9998834\tGSM9998835\tGSM9998836\tGSM9998837\tGSM9998838\n\
20671\t1\t4\t3\t2\t1\t6\t4\t3\n\
11461\t20\t25\t24\t26\t41\t44\t43\t46\n";
const MOUSE_COUNTS_URL: &str =
    "/geo/rnaseq_counts/GSE999nnn/GSE999883_raw_counts_GRCm38.p6_NCBI.tsv.gz";
const MOUSE_ANNOTATION: &str = "Mouse.GRCm38.p6.annot.tsv.gz";
const MOUSE_ANNOTATION_URL: &str = "/geo/rnaseq_counts/annot/Mouse.GRCm38.p6.annot.tsv.gz";
const MOUSE_PACKAGE: &str = "org.Mm.eg.db";
const MOUSE_KEPT: [&str; 4] = ["GSM9998831", "GSM9998832", "GSM9998835", "GSM9998836"];
const MOUSE_TITLES: [&str; 4] = ["control_1", "control_2", "treated_1", "treated_2"];

const SC_ACCESSION: &str = "GSE999880";
const SC_KEPT: [&str; 2] = ["GSM9998801", "GSM9998802"];
const SC_GROUP: &str = "disease status";
const SC_ARCHIVE: &str = "/geo/series/GSE999nnn/GSE999880/suppl/GSE999880_RAW.tar";
const SC_MANIFEST: &str = "/geo/series/GSE999nnn/GSE999880/suppl/filelist.txt";
const SC_FIRST_FILE: &str = "/geo/samples/GSM9998nnn/GSM9998801/suppl/GSM9998801_A_barcodes.tsv";

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("fixtures/geo/", $name))
    };
}

/// One authors' file attached to a GEO sample: its GSM, the name GEO lists it
/// under, and the (trimmed, not yet gzipped) real contents.
macro_rules! sample {
    ($study:literal, $gsm:literal, $file:literal) => {
        (
            $gsm,
            concat!($gsm, "_", $file, ".gz"),
            include_str!(concat!("fixtures/geo/", $study, "/", $gsm, "_", $file)),
        )
    };
}

type SampleFile = (&'static str, &'static str, &'static str);

// GSE337220: one gene-by-sample table whose columns carry the authors' names.
const WHOLE_STUDY: &str = "GSE337220";
const WHOLE_FILE: &str = "GSE337220_raw.counts.csv.gz";
const WHOLE_PATH: &str = "/geo/series/GSE337nnn/GSE337220/suppl/GSE337220_raw.counts.csv.gz";
const WHOLE_MATRIX_PATH: &str =
    "/geo/series/GSE337nnn/GSE337220/matrix/GSE337220_series_matrix.txt.gz";
const WHOLE_COUNTS: &str = fixture!("GSE337220_raw.counts.csv");
/// Column name, first GSM and GEO title of each condition; three replicates.
const WHOLE_GROUPS: [(&str, u32, &str); 6] = [
    ("HASMC_Con", 9850926, "HASMC_Baseline"),
    ("HASMC_Exp", 9850929, "HASMC_Stretch"),
    ("N1_Het_Con", 9850920, "NOTCH1_Baseline"),
    ("N1_Het_Exp", 9850923, "NOTCH1_Stretch"),
    ("WT_Con", 9850914, "Wildtype_Baseline"),
    ("WT_Exp", 9850917, "Wildtype_Stretch"),
];

// GSE196813: featureCounts, with GEO's own counts available as well.
const FEATURE_STUDY: &str = "GSE196813";
const FEATURE_FILE: &str = "GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt.gz";
const FEATURE_PATH: &str =
    "/geo/series/GSE196nnn/GSE196813/suppl/GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt.gz";
const FEATURE_COUNTS: &str = fixture!("GSE196813_featurecounts_MSKPCa3_KD_gencodev19.txt");
/// GEO's own count table for GSE196813 (header `GeneID`, then the GSM
/// numbers), unchanged. The mock also offers it as an authors' file, to
/// read a count table whose columns are GSM numbers; GEO has no such
/// submitter file in these fixtures.
const GSM_FILE: &str = "GSE196813_GSM_counts.tsv.gz";
const GSM_PATH: &str = "/geo/series/GSE196nnn/GSE196813/suppl/GSE196813_GSM_counts.tsv.gz";
const GSM_COUNTS: &str = fixture!("GSE196813.counts.tsv");
/// Knockdown and first GSM, two replicates each; GEO lists siYAPTAZ first.
const FEATURE_GROUPS: [(&str, u32); 5] = [
    ("siCtrl", 5901351),
    ("siFOSL1", 5901353),
    ("siTAZ", 5901355),
    ("siYAPTAZ", 5901357),
    ("siYAP", 5901359),
];

// GSE252513: human, one RSEM genes.results file per sample, and a RAW.tar of them.
const RSEM_STUDY: &str = "GSE252513";
const RSEM_FILES: [SampleFile; 6] = [
    sample!("GSE252513", "GSM8002418", "MN1_UMI_S112.genes.results.txt"),
    sample!("GSE252513", "GSM8002419", "MN2_UMI_S113.genes.results.txt"),
    sample!("GSE252513", "GSM8002420", "MN3_UMI_S114.genes.results.txt"),
    sample!("GSE252513", "GSM8002421", "MN4_UMI_S115.genes.results.txt"),
    sample!("GSE252513", "GSM8002422", "MN5_UMI_S116.genes.results.txt"),
    sample!("GSE252513", "GSM8002423", "MN6_UMI_S117.genes.results.txt"),
];
const RSEM_TITLES: [&str; 6] = [
    "astro_control_1",
    "astro_control_2",
    "astro_control_3",
    "astro_bhb_1",
    "astro_bhb_2",
    "astro_bhb_3",
];

// GSE159334: HTSeq counts per sample, with their summary lines.
const HTSEQ_STUDY: &str = "GSE159334";
const HTSEQ_FILES: [SampleFile; 6] = [
    sample!(
        "GSE159334",
        "GSM4826819",
        "FGG011_CS001_hg19uniqueAligned.genename.htcounts.txt"
    ),
    sample!(
        "GSE159334",
        "GSM4826820",
        "FGG011_CS002_hg19uniqueAligned.genename.htcounts.txt"
    ),
    sample!(
        "GSE159334",
        "GSM4826821",
        "FGG011_CS003_hg19uniqueAligned.genename.htcounts.txt"
    ),
    sample!(
        "GSE159334",
        "GSM4826822",
        "FGG011_CS004_hg19uniqueAligned.genename.htcounts.txt"
    ),
    sample!(
        "GSE159334",
        "GSM4826823",
        "FGG011_CS005_hg19uniqueAligned.genename.htcounts.txt"
    ),
    sample!(
        "GSE159334",
        "GSM4826824",
        "FGG011_CS006_hg19uniqueAligned.genename.htcounts.txt"
    ),
];
const HTSEQ_TITLES: [&str; 6] = [
    "Panc_PDX_18269_Veh_16d_rep1",
    "Panc_PDX_18269_Veh_16d_rep2",
    "Panc_PDX_18269_Veh_16d_rep3",
    "Panc_PDX_18269_LDE225_7d_rep1",
    "Panc_PDX_18269_LDE225_7d_rep2",
    "Panc_PDX_18269_LDE225_7d_rep3",
];

// GSE162734: FPKM only, one file per sample, and a RAW.tar of them.
const FPKM_STUDY: &str = "GSE162734";
const FPKM_FILES: [SampleFile; 6] = [
    sample!("GSE162734", "GSM4958651", "EV1_FPKM.txt"),
    sample!("GSE162734", "GSM4958652", "EV2_FPKM.txt"),
    sample!("GSE162734", "GSM4958653", "EV3_FPKM.txt"),
    sample!("GSE162734", "GSM4958654", "LACTB1_FPKM.txt"),
    sample!("GSE162734", "GSM4958655", "LACTB2_FPKM.txt"),
    sample!("GSE162734", "GSM4958656", "LACTB3_FPKM.txt"),
];

/// A file the mock serves, at the path GEO's FTP mirror has it.
struct Served {
    path: String,
    body: Vec<u8>,
}

struct Study {
    accession: &'static str,
    dir: &'static str,
    html: &'static str,
    soft: &'static str,
    matrix: Vec<u8>,
    /// The authors' files, series and sample, and any `_RAW.tar`.
    files: Vec<Served>,
    /// GEO's own listing of the series' `suppl` folder. GEO refuses to list
    /// most of them (HTTP 403), so most studies have none.
    index: Option<String>,
}

fn gzip(source: &str) -> Vec<u8> {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(source.as_bytes()).unwrap();
    gz.finish().unwrap()
}

fn sample_bucket(gsm: &str) -> String {
    format!("GSM{}nnn", &gsm[3..gsm.len() - 3])
}

impl Study {
    fn new(
        accession: &'static str,
        dir: &'static str,
        html: &'static str,
        soft: &'static str,
        matrix: &str,
    ) -> Self {
        Self {
            accession,
            dir,
            html,
            soft,
            matrix: gzip(matrix),
            files: Vec::new(),
            index: None,
        }
    }

    fn suppl(&self) -> String {
        let dir = self.dir.strip_suffix("matrix/").expect("a matrix folder");
        format!("{dir}suppl/")
    }

    /// Adds series files (gzipped as given), each sample's file and, when
    /// asked, the `_RAW.tar` GEO builds from the sample files.
    fn with_files(
        mut self,
        series: Vec<(&str, Vec<u8>)>,
        samples: &[SampleFile],
        archive: bool,
    ) -> Self {
        let suppl = self.suppl();
        self.files
            .extend(series.into_iter().map(|(name, body)| Served {
                path: format!("{suppl}{name}"),
                body,
            }));
        self.files
            .extend(samples.iter().map(|(gsm, name, text)| Served {
                path: format!("/geo/samples/{}/{gsm}/suppl/{name}", sample_bucket(gsm)),
                body: gzip(text),
            }));
        if archive {
            let mut tar = tar::Builder::new(Vec::new());
            for (_, name, text) in samples {
                let body = gzip(text);
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                tar.append_data(&mut header, name, body.as_slice()).unwrap();
            }
            self.files.push(Served {
                path: format!("{suppl}{}_RAW.tar", self.accession),
                body: tar.into_inner().unwrap(),
            });
        }
        self
    }

    fn with_index(mut self, index: impl Into<String>) -> Self {
        self.index = Some(index.into());
        self
    }
}

fn author_studies() -> Vec<Study> {
    vec![
        Study::new(
            WHOLE_STUDY,
            "/geo/series/GSE337nnn/GSE337220/matrix/",
            fixture!("GSE337220.html"),
            fixture!("GSE337220.soft"),
            fixture!("GSE337220.matrix.txt"),
        )
        .with_files(vec![(WHOLE_FILE, gzip(WHOLE_COUNTS))], &[], false)
        .with_index(fixture!("GSE337220.suppl.html")),
        Study::new(
            FEATURE_STUDY,
            "/geo/series/GSE196nnn/GSE196813/matrix/",
            fixture!("GSE196813.html"),
            fixture!("GSE196813.soft"),
            fixture!("GSE196813.matrix.txt"),
        )
        .with_files(
            vec![
                (FEATURE_FILE, gzip(FEATURE_COUNTS)),
                (GSM_FILE, gzip(GSM_COUNTS)),
            ],
            &[],
            false,
        )
        .with_index(format!(
            "<pre><a href=\"{FEATURE_FILE}\">{FEATURE_FILE}</a> 2022-03-01 10:00  {}  \n<a href=\"{GSM_FILE}\">{GSM_FILE}</a> 2022-03-01 10:00  {}  \n</pre>\n",
            gzip(FEATURE_COUNTS).len(),
            gzip(GSM_COUNTS).len()
        )),
        Study::new(
            RSEM_STUDY,
            "/geo/series/GSE252nnn/GSE252513/matrix/",
            fixture!("GSE252513.html"),
            fixture!("GSE252513.soft"),
            fixture!("GSE252513.matrix.txt"),
        )
        .with_files(vec![], &RSEM_FILES, true),
        Study::new(
            HTSEQ_STUDY,
            "/geo/series/GSE159nnn/GSE159334/matrix/",
            fixture!("GSE159334.html"),
            fixture!("GSE159334.soft"),
            fixture!("GSE159334.matrix.txt"),
        )
        .with_files(vec![], &HTSEQ_FILES, true),
        Study::new(
            FPKM_STUDY,
            "/geo/series/GSE162nnn/GSE162734/matrix/",
            fixture!("GSE162734.html"),
            fixture!("GSE162734.soft"),
            fixture!("GSE162734.matrix.txt"),
        )
        .with_files(vec![], &FPKM_FILES, true),
    ]
}

/// GEO's own count tables for the author studies that also have them.
fn ready_counts() -> Vec<Served> {
    [
        (
            "/geo/rnaseq_counts/GSE196nnn/GSE196813_raw_counts_GRCh38.p13_NCBI.tsv.gz",
            fixture!("GSE196813.counts.tsv"),
        ),
        (
            "/geo/rnaseq_counts/GSE159nnn/GSE159334_raw_counts_GRCh38.p13_NCBI.tsv.gz",
            fixture!("GSE159334.counts.tsv"),
        ),
        (
            "/geo/rnaseq_counts/GSE162nnn/GSE162734_raw_counts_GRCh38.p13_NCBI.tsv.gz",
            fixture!("GSE162734.counts.tsv"),
        ),
        (
            "/geo/rnaseq_counts/GSE999nnn/GSE999882_raw_counts_GRCh38.p13_NCBI.tsv.gz",
            "GeneID\tGSM9998821\n1\t2\n",
        ),
    ]
    .into_iter()
    .map(|(path, text)| Served {
        path: path.into(),
        body: gzip(text),
    })
    .collect()
}

fn tenx_h5() -> Vec<u8> {
    let mut file = hdf5_pure::FileBuilder::new();
    let mut matrix = file.create_group("matrix");
    let mut features = matrix.create_group("features");
    features
        .create_dataset("id")
        .with_vlen_strings(&["g1", "g2"]);
    features
        .create_dataset("name")
        .with_vlen_strings(&["MT-CO1", "CD4"]);
    features
        .create_dataset("feature_type")
        .with_vlen_strings(&["Gene Expression", "Gene Expression"]);
    matrix.add_group(features.finish());
    matrix
        .create_dataset("barcodes")
        .with_vlen_strings(&["AAA-1", "TTT-1"]);
    matrix.create_dataset("shape").with_i32_data(&[2, 2]);
    matrix.create_dataset("data").with_i32_data(&[5, 7]);
    matrix.create_dataset("indices").with_i32_data(&[0, 1]);
    matrix.create_dataset("indptr").with_i32_data(&[0, 1, 2]);
    file.add_group(matrix.finish());
    file.finish().unwrap()
}

fn single_cell_studies() -> [Study; 3] {
    let barcodes = fixture!("GSE999880.barcodes.tsv");
    let genes = fixture!("GSE999880.genes.tsv");
    let features = fixture!("GSE999880.features.tsv");
    let matrix = fixture!("GSE999880.mtx");
    let v2 = "%%MatrixMarket matrix coordinate integer general\n2 2 2\n1 1 5\n2 2 7\n";
    let raw = "%%MatrixMarket matrix coordinate integer general\n2 100001 2\n1 1 5\n2 2 7\n";
    let mut study = Study::new(
        SC_ACCESSION,
        "/geo/series/GSE999nnn/GSE999880/matrix/",
        fixture!("GSE999880.html"),
        fixture!("GSE999880.soft"),
        fixture!("GSE999880.matrix.txt"),
    )
    .with_files(
        vec![(
            "filelist.txt",
            fixture!("GSE999880.filelist.txt").as_bytes().to_vec(),
        )],
        &[
            ("GSM9998802", "GSM9998802_B_5DGE_barcodes.tsv.gz", barcodes),
            ("GSM9998802", "GSM9998802_B_5DGE_features.tsv.gz", features),
            ("GSM9998802", "GSM9998802_B_5DGE_matrix.mtx.gz", matrix),
            (
                "GSM9998806",
                "GSM9998806_filtered_barcodes.tsv.gz",
                barcodes,
            ),
            ("GSM9998806", "GSM9998806_filtered_genes.tsv.gz", genes),
            ("GSM9998806", "GSM9998806_filtered_matrix.mtx.gz", raw),
        ],
        false,
    );
    let mut sample_file = |sample: &str, name: &str, body| {
        study.files.push(Served {
            path: format!(
                "/geo/samples/{}/{sample}/suppl/{name}",
                sample_bucket(sample)
            ),
            body,
        });
    };
    for (name, contents) in [
        ("barcodes.tsv", barcodes),
        ("genes.tsv", genes),
        ("matrix.mtx", v2),
    ] {
        sample_file(
            "GSM9998801",
            &format!("GSM9998801_A_{name}"),
            contents.as_bytes().to_vec(),
        );
    }
    let h5 = tenx_h5();
    for (sample, name) in [
        ("GSM9998803", "A"),
        ("GSM9998803", "B_filtered_feature_bc_matrix"),
        ("GSM9998804", "unfiltered"),
        ("GSM9998805", "A"),
        ("GSM9998805", "B"),
    ] {
        sample_file(sample, &format!("{sample}_{name}.h5"), h5.clone());
    }
    let whole = Study::new(
        "GSE999881",
        "/geo/series/GSE999nnn/GSE999881/matrix/",
        fixture!("GSE999881.html"),
        fixture!("GSE999881.soft"),
        fixture!("GSE999881.matrix.txt"),
    );
    let mut mislabelled = Study::new(
        "GSE999882",
        "/geo/series/GSE999nnn/GSE999882/matrix/",
        fixture!("GSE999882.html"),
        fixture!("GSE999882.soft"),
        fixture!("GSE999882.matrix.txt"),
    );
    for sample in ["GSM9998821", "GSM9998822"] {
        mislabelled.files.push(Served {
            path: format!(
                "/geo/samples/GSM9998nnn/{sample}/suppl/{sample}_filtered_feature_bc_matrix.h5"
            ),
            body: h5.clone(),
        });
    }
    [study, whole, mislabelled]
}

fn study_fixtures() -> Vec<Study> {
    let mut studies = vec![
        Study::new(
            ACCESSION,
            "/geo/series/GSE159nnn/GSE159851/matrix/",
            fixture!("GSE159851.html"),
            fixture!("GSE159851.soft"),
            fixture!("GSE159851.matrix.txt"),
        ),
        Study::new(
            "GSE2553",
            "/geo/series/GSE2nnn/GSE2553/matrix/",
            fixture!("GSE2553.html"),
            fixture!("GSE2553.soft"),
            fixture!("GSE2553.matrix.txt"),
        ),
        Study::new(
            "GSE10143",
            "/geo/series/GSE10nnn/GSE10143/matrix/",
            fixture!("GSE10143.html"),
            fixture!("GSE10143.soft"),
            fixture!("GSE10143.matrix.txt"),
        ),
    ];
    studies.extend(author_studies());
    studies.extend(single_cell_studies());
    studies
}

fn mouse_study() -> Study {
    let mut study = Study::new(
        MOUSE_ACCESSION,
        "/geo/series/GSE999nnn/GSE999883/matrix/",
        r#"<h2>Submitter-supplied data</h2>
<a href="/geo/download/?acc=GSE999883&amp;type=rnaseq_counts&amp;format=file&amp;file=GSE999883_raw_counts_GRCm38.p6_NCBI.tsv.gz">Raw counts</a>
<a href="/geo/download/?type=rnaseq_counts&amp;format=file&amp;file=Mouse.GRCm38.p6.annot.tsv.gz">Gene annotation</a>"#,
        "\
^SERIES = GSE999883\n\
!Series_title = Mouse annotation test\n\
!Series_type = Expression profiling by high throughput sequencing\n",
        "\
!Sample_geo_accession\tGSM9998831\tGSM9998832\tGSM9998833\tGSM9998834\tGSM9998835\tGSM9998836\tGSM9998837\tGSM9998838\n\
!Sample_title\tcontrol_1\tcontrol_2\tcontrol_3\tcontrol_4\ttreated_1\ttreated_2\ttreated_3\ttreated_4\n\
!Sample_organism_ch1\tMus musculus\tMus musculus\tMus musculus\tMus musculus\tMus musculus\tMus musculus\tMus musculus\tMus musculus\n\
!Sample_characteristics_ch1\ttreatment: control\ttreatment: control\ttreatment: control\ttreatment: control\ttreatment: treated\ttreatment: treated\ttreatment: treated\ttreatment: treated\n\
!series_matrix_table_begin\n",
    );
    study.files.push(Served {
        path: MOUSE_COUNTS_URL.into(),
        body: gzip(MOUSE_COUNTS),
    });
    study
}

fn mouse_checks_enabled() -> bool {
    let enabled = std::env::var("SANDHILL_GEO_MOUSE").as_deref() == Ok("1");
    if !enabled {
        eprintln!("skipping manual mouse GEO check: set SANDHILL_GEO_MOUSE=1");
    }
    enabled
}

#[derive(Clone, Copy)]
enum AnnotationTransfer {
    Complete,
    Hold,
    Truncate,
}

struct MockData {
    studies: Vec<Study>,
    ready: Vec<Served>,
    /// Every path asked for, in order, without its query.
    requests: Mutex<Vec<String>>,
    /// The authors' file whose transfer stops half way until released.
    hold: Mutex<Option<String>>,
    author_release: Notify,
    counts: Vec<u8>,
    counts_refusals: AtomicUsize,
    annotation: Vec<u8>,
    transfer: AnnotationTransfer,
    annotation_requested: AtomicBool,
    mouse_annotation_ftp_requested: AtomicBool,
    mouse_annotation_web_requested: AtomicBool,
    biosample_unavailable: AtomicBool,
    biosample_requests: Mutex<Vec<String>>,
    release: Notify,
}

impl MockData {
    fn requested(&self, path: &str) -> usize {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|asked| *asked == path)
            .count()
    }

    fn served(&self, path: &str) -> &Served {
        self.studies
            .iter()
            .flat_map(|study| study.files.iter())
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("{path} isn't a served file"))
    }
}

struct MockGeo {
    origin: String,
    data: Arc<MockData>,
    task: JoinHandle<()>,
}

impl MockGeo {
    async fn start(transfer: AnnotationTransfer) -> Self {
        Self::with_studies(transfer, study_fixtures()).await
    }

    async fn with_studies(transfer: AnnotationTransfer, studies: Vec<Study>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let data = Arc::new(MockData {
            studies,
            ready: ready_counts(),
            requests: Mutex::new(Vec::new()),
            hold: Mutex::new(None),
            author_release: Notify::new(),
            counts: gzip(COUNTS),
            counts_refusals: AtomicUsize::new(0),
            annotation: gzip(ANNOTATION),
            transfer,
            annotation_requested: AtomicBool::new(false),
            mouse_annotation_ftp_requested: AtomicBool::new(false),
            mouse_annotation_web_requested: AtomicBool::new(false),
            biosample_unavailable: AtomicBool::new(false),
            biosample_requests: Mutex::new(Vec::new()),
            release: Notify::new(),
        });
        let routes = data.clone();
        let task = tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                tokio::select! {
                    accepted = listener.accept() => {
                        let (stream, _) = accepted.unwrap();
                        let routes = routes.clone();
                        connections.spawn(async move { serve(stream, &routes).await });
                    }
                    completed = connections.join_next(), if !connections.is_empty() => {
                        // GEO only needs the first counts line during lookup, and can close
                        // the connection before the mock finishes sending the rest.
                        if let Some(Err(error)) = completed {
                            panic!("mock HTTP task failed: {error}");
                        }
                    }
                }
            }
        });
        Self { origin, data, task }
    }
}

impl Drop for MockGeo {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(stream: TcpStream, data: &MockData) -> io::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut request = String::new();
    reader.read_line(&mut request).await?;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).await? == 0 || header == "\r\n" {
            break;
        }
    }
    let mut stream = reader.into_inner();
    let mut fields = request.split_whitespace();
    if fields.next() != Some("GET") {
        return send(&mut stream, "405 Method Not Allowed", b"").await;
    }
    let target = fields.next().unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    data.requests.lock().unwrap().push(path.to_owned());
    let param = |key| {
        query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(k, value)| (k == key).then_some(value))
    };
    let study = data
        .studies
        .iter()
        .find(|study| Some(study.accession) == param("acc"));
    match (path, study) {
        ("/entrez/eutils/efetch.fcgi", _)
            if param("db") == Some("biosample") && param("retmode") == Some("xml") =>
        {
            data.biosample_requests
                .lock()
                .unwrap()
                .push(param("id").unwrap_or_default().to_owned());
            return if data.biosample_unavailable.load(Ordering::Relaxed) {
                send(&mut stream, "503 Service Unavailable", b"").await
            } else {
                send(&mut stream, "200 OK", BIOSAMPLE.as_bytes()).await
            };
        }
        ("/geo/download/", Some(study)) if param("file").is_none() => {
            return send(&mut stream, "200 OK", study.html.as_bytes()).await;
        }
        ("/geo/download/", Some(study))
            if study.accession == ACCESSION
                && param("type") == Some("rnaseq_counts")
                && param("format") == Some("file")
                && param("file") == Some(COUNTS_FILE) =>
        {
            let headers = format!(
                "HTTP/1.1 302 Found\r\nLocation: {COUNTS_URL}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            return stream.write_all(headers.as_bytes()).await;
        }
        ("/geo/query/acc.cgi", Some(study))
            if param("targ") == Some("self")
                && param("form") == Some("text")
                && param("view") == Some("quick") =>
        {
            return send(&mut stream, "200 OK", study.soft.as_bytes()).await;
        }
        (COUNTS_URL, _) => {
            if data
                .counts_refusals
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                .is_ok()
            {
                return send(&mut stream, "403 Forbidden", b"").await;
            }
            return send(&mut stream, "200 OK", &data.counts).await;
        }
        (MOUSE_ANNOTATION_URL, _) => {
            data.mouse_annotation_ftp_requested
                .store(true, Ordering::Relaxed);
            return send(&mut stream, "403 Forbidden", b"").await;
        }
        ("/geo/download/", _)
            if param("type") == Some("rnaseq_counts")
                && param("format") == Some("file")
                && param("file") == Some(MOUSE_ANNOTATION) =>
        {
            data.mouse_annotation_web_requested
                .store(true, Ordering::Relaxed);
            let body = b"<!doctype html><title>Checking your browser - reCAPTCHA</title>";
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).await?;
            return stream.write_all(body).await;
        }
        (ANNOTATION_URL, _) => {
            data.annotation_requested.store(true, Ordering::Relaxed);
            let payload = &data.annotation;
            headers(&mut stream, "200 OK", payload.len()).await?;
            if matches!(data.transfer, AnnotationTransfer::Complete) {
                return stream.write_all(payload).await;
            }
            let (first, second) = payload.split_at(payload.len() / 2);
            stream.write_all(first).await?;
            if matches!(data.transfer, AnnotationTransfer::Truncate) {
                return stream.shutdown().await;
            }
            data.release.notified().await;
            return stream.write_all(second).await;
        }
        _ => {}
    }
    if let Some(ready) = data.ready.iter().find(|ready| ready.path == path) {
        return send(&mut stream, "200 OK", &ready.body).await;
    }
    if let Some(page) = index_page(data, path) {
        return match page {
            Some(page) => send(&mut stream, "200 OK", page.as_bytes()).await,
            None => send(&mut stream, "403 Forbidden", b"").await,
        };
    }
    for study in &data.studies {
        if let Some(file) = study.files.iter().find(|file| file.path == path) {
            return serve_file(&mut stream, data, file).await;
        }
        if let Some(file) = path.strip_prefix(study.dir) {
            let matrix = format!("{}_series_matrix.txt.gz", study.accession);
            if file.is_empty() {
                let listing = format!("<a href=\"{matrix}\">{matrix}</a>\n");
                return send(&mut stream, "200 OK", listing.as_bytes()).await;
            }
            if file == matrix {
                return send(&mut stream, "200 OK", &study.matrix).await;
            }
        }
    }
    send(&mut stream, "404 Not Found", b"not in GEO fixtures").await
}

async fn headers(stream: &mut TcpStream, status: &str, len: usize) -> io::Result<()> {
    let header = format!("HTTP/1.1 {status}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n");
    stream.write_all(header.as_bytes()).await
}

async fn send(stream: &mut TcpStream, status: &str, body: &[u8]) -> io::Result<()> {
    headers(stream, status, body.len()).await?;
    stream.write_all(body).await
}

async fn serve_file(stream: &mut TcpStream, data: &MockData, file: &Served) -> io::Result<()> {
    let held = data.hold.lock().unwrap().as_deref() == Some(file.path.as_str());
    if !held {
        return send(stream, "200 OK", &file.body).await;
    }
    headers(stream, "200 OK", file.body.len()).await?;
    let (first, second) = file.body.split_at(file.body.len() / 2);
    stream.write_all(first).await?;
    data.author_release.notified().await;
    stream.write_all(second).await
}

/// The folder listings GEO's FTP mirror gives: `Some(None)` is a folder it
/// refuses to list (most series' `suppl` folders), and a sample's folder is
/// listed in the same Apache layout as the saved real one.
fn index_page(data: &MockData, path: &str) -> Option<Option<String>> {
    if let Some(study) = data.studies.iter().find(|study| study.suppl() == path) {
        return Some(study.index.clone());
    }
    if path == "/geo/samples/GSM9998nnn/GSM9998801/suppl/" {
        return Some(Some(fixture!("GSM9998801.suppl.html").into()));
    }
    if path == "/geo/samples/GSM9998nnn/GSM9998802/suppl/" {
        return Some(None);
    }
    if !path.starts_with("/geo/samples/") || !path.ends_with('/') {
        return None;
    }
    let files: Vec<_> = data
        .studies
        .iter()
        .flat_map(|study| study.files.iter())
        .filter(|file| {
            file.path
                .rsplit_once('/')
                .is_some_and(|(dir, _)| dir.len() + 1 == path.len() && path.starts_with(dir))
        })
        .collect();
    if files.is_empty() {
        return None;
    }
    let folder = path.trim_end_matches('/');
    let parent = folder.rsplit_once('/').map_or("/", |(parent, _)| parent);
    let mut page = format!(
        "<!DOCTYPE HTML PUBLIC \"-//W3C//DTD HTML 3.2 Final//EN\">\n<html>\n <head>\n  <title>Index of {folder}</title>\n </head>\n <body>\n<h1>Index of {folder}</h1>\n<pre>Name                                  Last modified      Size  <hr><a href=\"{parent}/\">Parent Directory</a>                                           -   \n"
    );
    for file in files {
        let name = file.path.rsplit('/').next().unwrap();
        page.push_str(&format!(
            "<a href=\"{name}\">{name}</a> 2021-04-13 08:20  {}  \n",
            file.body.len()
        ));
    }
    page.push_str("<hr></pre>\n</body>\n</html>\n");
    Some(Some(page))
}

fn home_command(program: impl AsRef<Path>, home: &Path) -> Command {
    let mut command = Command::new(program.as_ref());
    command
        .current_dir(home)
        .env("HOME", home)
        .env("R_USER", home)
        .env("R_PROFILE_USER", "/dev/null")
        .env("R_ENVIRON_USER", "/dev/null")
        .env("R_USER_CACHE_DIR", home.join("r-cache"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("JUPYTER_DATA_DIR", home.join("jupyter"))
        .env("JUPYTER_PATH", home.join("jupyter"))
        .env("JUPYTER_CONFIG_DIR", home.join("jupyter-config"))
        .env("JUPYTER_RUNTIME_DIR", home.join("jupyter-runtime"));
    command
}

const GB: u64 = 1024 * 1024 * 1024;

struct TestPlace {
    root: common::TempDir,
    home: PathBuf,
    projects: PathBuf,
    geo_disk_bytes: u64,
    geo_free_bytes: u64,
}

impl TestPlace {
    fn new() -> Self {
        let root = common::tempdir().unwrap();
        let home = root.path().join("home");
        let projects = root.path().join("projects");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&projects).unwrap();
        Self {
            root,
            home,
            projects,
            geo_disk_bytes: 400 * GB,
            geo_free_bytes: 200 * GB,
        }
    }

    async fn start(
        &self,
        mock: Option<&MockGeo>,
        user_libs: Option<&std::ffi::OsStr>,
    ) -> (Child, Client) {
        self.start_with_python(mock, user_libs, None).await
    }

    async fn start_with_python(
        &self,
        mock: Option<&MockGeo>,
        user_libs: Option<&std::ffi::OsStr>,
        python: Option<&Path>,
    ) -> (Child, Client) {
        let state = self.root.path().join("s");
        let mut command = home_command(env!("CARGO_BIN_EXE_sandhilld"), &self.home);
        command
            .arg("--state-dir")
            .arg(&state)
            .arg("serve")
            .envs(common::daemon_env(self.root.path(), false))
            .envs(python.map(common::pin_env));
        if let Some(mock) = mock {
            command
                .env("SANDHILL_GEO_WEB", &mock.origin)
                .env("SANDHILL_GEO_FTP", &mock.origin)
                .env("SANDHILL_GEO_EUTILS", &mock.origin)
                .env(
                    "SANDHILL_TEST_GEO_DISK_BYTES",
                    format!("{},{}", self.geo_disk_bytes, self.geo_free_bytes),
                )
                .env("NO_PROXY", "127.0.0.1");
        } else {
            command
                .env_remove("SANDHILL_GEO_WEB")
                .env_remove("SANDHILL_GEO_FTP")
                .env_remove("SANDHILL_GEO_EUTILS");
        }
        if let Some(libs) = user_libs {
            command.env("R_LIBS_USER", libs);
        }
        let mut daemon = command
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let socket = state.join("sandhilld.sock");
        timeout(Duration::from_secs(10), async {
            loop {
                if let Ok(client) = Client::connect_unix(&socket).await {
                    return client;
                }
                assert!(daemon.try_wait().unwrap().is_none(), "sandhilld exited");
                sleep(Duration::from_millis(40)).await;
            }
        })
        .await
        .map(|client| (daemon, client))
        .expect("sandhilld did not start")
    }

    fn create(&self, name: &str, group: Option<&str>, task: &str) -> Call {
        Call::GuidedCreateGeo {
            language: Default::default(),
            accession: ACCESSION.into(),
            parent: self.projects.to_string_lossy().into_owned(),
            name: name.into(),
            samples: KEPT.map(str::to_owned).to_vec(),
            group: group.map(str::to_owned),
            also_use: Vec::new(),
            combine: Vec::new(),
            task: task.into(),
            source: GeoCountSource::Ready,
        }
    }

    fn create_mouse(&self) -> Call {
        Call::GuidedCreateGeo {
            language: Default::default(),
            accession: MOUSE_ACCESSION.into(),
            parent: self.projects.to_string_lossy().into_owned(),
            name: "Mouse GEO".into(),
            samples: MOUSE_KEPT.map(str::to_owned).to_vec(),
            group: Some("treatment".into()),
            also_use: Vec::new(),
            combine: Vec::new(),
            task: "mouse".into(),
            source: GeoCountSource::Ready,
        }
    }

    fn create_tenx(
        &self,
        accession: &str,
        samples: &[&str],
        group: Option<&str>,
        task: &str,
    ) -> Call {
        Call::GuidedCreateGeo {
            language: Default::default(),
            accession: accession.into(),
            parent: self.projects.to_string_lossy().into_owned(),
            name: task.into(),
            samples: samples.iter().copied().map(str::to_owned).collect(),
            group: group.map(str::to_owned),
            also_use: Vec::new(),
            combine: Vec::new(),
            task: task.into(),
            source: GeoCountSource::Tenx,
        }
    }

    /// Keeps the samples of `spec.matches`, as the Guide does.
    fn create_authors(&self, spec: AuthorCreate<'_>) -> Call {
        let mut samples: Vec<String> = Vec::new();
        for entry in &spec.matches {
            if !samples.contains(&entry.gsm) {
                samples.push(entry.gsm.clone());
            }
        }
        Call::GuidedCreateGeo {
            language: Default::default(),
            accession: spec.accession.into(),
            parent: self.projects.to_string_lossy().into_owned(),
            name: spec.name.into(),
            samples,
            group: spec.group.map(str::to_owned),
            also_use: Vec::new(),
            combine: Vec::new(),
            task: spec.task.into(),
            source: GeoCountSource::Authors {
                preview: spec.preview.into(),
                matches: spec.matches,
            },
        }
    }
}

async fn lookup(client: &Client, query: &str) -> GeoStudy {
    client
        .call(Call::GeoLookup {
            query: query.into(),
        })
        .await
        .unwrap()
}

async fn record(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.into(),
        })
        .await
        .unwrap()
}

fn input(analysis: &GuidedAnalysis, role: GuidedInputRole) -> &GuidedInput {
    analysis
        .inputs
        .iter()
        .find(|item| item.role == role)
        .unwrap()
}

fn read_gzip(path: impl AsRef<Path>) -> String {
    let mut contents = String::new();
    GzDecoder::new(fs::File::open(path).unwrap())
        .read_to_string(&mut contents)
        .unwrap();
    contents
}

fn sha256(bytes: &[u8]) -> String {
    sandhill_proto::hex(&Sha256::digest(bytes))
}

fn check_download<'a>(
    item: &'a GuidedInput,
    project: &Path,
    source_path: &str,
    original: &[u8],
) -> &'a str {
    let downloaded = item.downloaded.as_ref().unwrap();
    assert_eq!(downloaded.accession, ACCESSION);
    assert_eq!(downloaded.genome, GENOME);
    assert!(item.source.ends_with(source_path), "{}", item.source);
    assert_eq!(downloaded.sha256, sha256(original));
    assert_eq!(
        item.sha256,
        sha256(&fs::read(project.join(&item.file)).unwrap())
    );
    assert_date(&downloaded.date);
    &downloaded.date
}

fn assert_date(date: &str) {
    let bytes = date.as_bytes();
    assert_eq!(bytes.len(), 10, "{date}");
    assert!(bytes.iter().enumerate().all(|(i, c)| {
        if matches!(i, 4 | 7) {
            *c == b'-'
        } else {
            c.is_ascii_digit()
        }
    }));
}

#[tokio::test]
async fn looks_up_and_creates_a_geo_analysis_with_selected_samples() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let study = lookup(
        &client,
        "https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE159851",
    )
    .await;
    assert_eq!(study.accession, ACCESSION);
    assert!(study.url.contains("acc=GSE159851"), "{}", study.url);
    assert!(study.title.starts_with("Blood-brain barrier alterations"));
    assert_eq!(study.organism, "Homo sapiens");
    assert!(study.summary.starts_with("Brain tumors"));
    assert_eq!(
        study.availability,
        GeoAvailability::Ready {
            genome: GENOME.into()
        }
    );
    let header = COUNTS.lines().next().unwrap();
    assert_eq!(
        study
            .samples
            .iter()
            .map(|s| s.gsm.as_str())
            .collect::<Vec<_>>(),
        header.split('\t').skip(1).collect::<Vec<_>>()
    );
    assert_eq!(study.samples[0].title, "GBM_3");
    assert_eq!(study.samples[0].characteristics[GROUP], GBM);
    assert!(study.labels.iter().any(|label| label == GROUP));
    assert_eq!(study.samples[0].characteristics["Sex"], "male");
    assert_eq!(study.samples[3].characteristics["Sex"], "female");
    assert!(!study.biosample_unavailable);
    assert_suggested_names(&study);
    assert_eq!(
        *mock.data.biosample_requests.lock().unwrap(),
        [READY_BIOSAMPLE_IDS]
    );

    let none = lookup(&client, "gse2553").await;
    assert_eq!(none.accession, "GSE2553");
    assert_eq!(none.title, "NHGRI_Sarcoma_Baird");
    assert_eq!(none.availability, GeoAvailability::NoCounts);
    let superseries = lookup(&client, "GSE10143").await;
    assert_eq!(
        superseries.availability,
        GeoAvailability::SuperSeries {
            parts: ["GSE10140", "GSE10141", "GSE10142"]
                .map(str::to_owned)
                .to_vec(),
        }
    );
    let invalid = client
        .call::<GeoStudy>(Call::GeoLookup {
            query: "GSM4848463".into(),
        })
        .await;
    assert!(
        matches!(&invalid, Err(ClientError::Remote(message)) if message.contains("isn't a GEO study number")),
        "{invalid:?}"
    );
    let missing = client
        .call::<GeoStudy>(Call::GeoLookup {
            query: "GSE999999999".into(),
        })
        .await;
    assert!(
        matches!(missing, Err(ClientError::Remote(_))),
        "{missing:?}"
    );

    let folder: String = client
        .call(place.create("Selected samples", Some(GROUP), "selected"))
        .await
        .unwrap();
    assert_eq!(
        *mock.data.biosample_requests.lock().unwrap(),
        [READY_BIOSAMPLE_IDS, KEPT_BIOSAMPLE_IDS]
    );
    let project = Path::new(&folder);
    assert_eq!(
        project,
        fs::canonicalize(place.projects.join("Selected samples")).unwrap()
    );
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(trusted.iter().any(|item| Path::new(&item.path) == project));
    let analysis = record(&client, &folder).await;
    assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
    assert_eq!(analysis.inputs.len(), 4);
    for item in &analysis.inputs {
        assert!(
            fs::symlink_metadata(project.join(&item.file))
                .unwrap()
                .is_file(),
            "{}",
            item.file
        );
    }
    let status: GuidedInputsStatus = client
        .call(Call::GuidedInputs {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert!(!status.linked && status.missing.is_empty(), "{status:?}");
    let counts = input(&analysis, GuidedInputRole::Counts);
    let sheet = input(&analysis, GuidedInputRole::SampleSheet);
    let matrix = input(&analysis, GuidedInputRole::SeriesMatrix);
    let annotation = input(&analysis, GuidedInputRole::GeneAnnotation);
    assert_eq!(counts.file, "data/GSE159851_raw_counts.tsv.gz");
    assert_eq!(sheet.file, "data/GSE159851_samples.tsv");
    assert_eq!(matrix.file, "data/GSE159851_series_matrix.txt.gz");
    assert_eq!(annotation.file, "data/Human.GRCh38.p13.annot.tsv.gz");
    assert!(sheet.downloaded.is_none());
    let date = check_download(counts, project, COUNTS_URL, &mock.data.counts);
    assert_ne!(counts.sha256, counts.downloaded.as_ref().unwrap().sha256);
    assert_eq!(
        date,
        check_download(matrix, project, MATRIX_URL, &mock.data.studies[0].matrix)
    );
    assert_eq!(
        date,
        check_download(annotation, project, ANNOTATION_URL, &mock.data.annotation)
    );
    assert_eq!(matrix.sha256, matrix.downloaded.as_ref().unwrap().sha256);
    assert_eq!(
        annotation.sha256,
        annotation.downloaded.as_ref().unwrap().sha256
    );

    let local = read_gzip(project.join(&counts.file));
    let mut rows = local.lines();
    assert_eq!(
        rows.next().unwrap().split('\t').collect::<Vec<_>>(),
        [&["GeneID"][..], &TITLES].concat()
    );
    let columns = KEPT.map(|gsm| header.split('\t').position(|name| name == gsm).unwrap());
    let rows = rows.collect::<Vec<_>>();
    assert_eq!(rows.len(), COUNTS.lines().count() - 1);
    for (output, original) in rows.into_iter().zip(COUNTS.lines().skip(1)) {
        let source = original.split('\t').collect::<Vec<_>>();
        let expected = [
            vec![source[0]],
            columns.map(|column| source[column]).to_vec(),
        ]
        .concat();
        assert_eq!(output.split('\t').collect::<Vec<_>>(), expected);
    }

    let sheet = fs::read_to_string(project.join(&sheet.file)).unwrap();
    let mut lines = sheet.lines();
    let names = lines.next().unwrap().split('\t').collect::<Vec<_>>();
    let gsm = names
        .iter()
        .position(|field| field.eq_ignore_ascii_case("gsm"))
        .unwrap();
    let tissue = names.iter().position(|field| *field == GROUP).unwrap();
    let samples = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .collect::<Vec<_>>();
    assert_eq!(samples.len(), TITLES.len());
    for (i, row) in samples.iter().enumerate() {
        assert_eq!(row[0], TITLES[i]);
        assert_eq!(row[gsm], KEPT[i]);
        assert_eq!(row[tissue], if i < 3 { GBM } else { CONTROL });
    }
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let assignments = TITLES
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            (
                name.to_owned(),
                if i < 3 { GBM } else { CONTROL }.to_owned(),
            )
        })
        .collect();
    assert_eq!(
        card.factors,
        Some(Known::told(vec![QuickFactor::from_pairs(
            GROUP.into(),
            assignments
        )]))
    );

    let title_grouped: String = client
        .call(place.create("Grouped by title", Some(GEO_TITLE_GROUP), "title-grouped"))
        .await
        .unwrap();
    let title_analysis = record(&client, &title_grouped).await;
    let title_sheet = fs::read_to_string(
        Path::new(&title_grouped).join(&input(&title_analysis, GuidedInputRole::SampleSheet).file),
    )
    .unwrap();
    assert!(
        title_sheet
            .lines()
            .next()
            .unwrap()
            .ends_with(GEO_TITLE_GROUP)
    );
    assert!(title_sheet.lines().nth(1).unwrap().ends_with("\tGBM"));
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: title_grouped,
        })
        .await
        .unwrap();
    let factor = &card.factors.unwrap().value[0];
    assert_eq!(factor.name, GEO_TITLE_GROUP);
    assert_eq!(factor.levels, ["control", "GBM"]);

    let report: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(project.join(report.file)).unwrap();
    assert!(report.contains(&format!("Raw counts were downloaded from NCBI GEO ({ACCESSION}, NCBI-generated RNA-seq counts, {GENOME}) on {date}.")), "{report}");
    assert!(report.contains("Gene symbols came from GEO's gene annotation for GRCh38.p13."));
    assert!(analysis.geo_symbol_package.is_none());

    let ungrouped: String = client
        .call(place.create("Ungrouped samples", None, "ungrouped"))
        .await
        .unwrap();
    let card: QuickCard = client
        .call(Call::QuickCard { project: ungrouped })
        .await
        .unwrap();
    assert_eq!(card.factors, Some(Known::told(vec![])));
}

fn assert_suggested_names(study: &GeoStudy) {
    assert_eq!(study.suggested_group.as_deref(), Some(GEO_SOURCE_NAME));
    let names = geo_group_names(&study.samples, GEO_SOURCE_NAME);
    assert_eq!(names.len(), 3);
    assert_eq!(names["human glioblastoma multiforme"], GLIOBLASTOMA);
    assert_eq!(names["human brain control"], BRAIN_CONTROL);
    assert_eq!(names["human brain adenocarcinoma metastasis"], METASTASIS);
}

#[tokio::test]
async fn uses_geo_source_names_when_biosample_is_unavailable() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    mock.data
        .biosample_unavailable
        .store(true, Ordering::Relaxed);
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, ACCESSION).await;
    assert!(study.biosample_unavailable);
    assert_eq!(study.samples[0].characteristics["Sex"], "M");
    assert_suggested_names(&study);

    let mut create = place.create(
        "Without BioSample",
        study.suggested_group.as_deref(),
        "fallback",
    );
    let Call::GuidedCreateGeo { samples, .. } = &mut create else {
        unreachable!()
    };
    *samples = study
        .samples
        .iter()
        .map(|sample| sample.gsm.clone())
        .collect();
    let folder: String = client.call(create).await.unwrap();
    let card: QuickCard = client
        .call(Call::QuickCard { project: folder })
        .await
        .unwrap();
    let factor = &card.factors.unwrap().value[0];
    assert_eq!(factor.name, GEO_SOURCE_NAME);
    assert_eq!(factor.levels, [BRAIN_CONTROL, GLIOBLASTOMA, METASTASIS]);
    assert_eq!(
        *mock.data.biosample_requests.lock().unwrap(),
        [READY_BIOSAMPLE_IDS; 2]
    );
}

#[tokio::test]
async fn mouse_geo_creates_an_analysis_when_annotation_is_unavailable() {
    if !mouse_checks_enabled() {
        return;
    }
    let mock = MockGeo::with_studies(AnnotationTransfer::Complete, vec![mouse_study()]).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let study = lookup(&client, MOUSE_ACCESSION).await;
    assert_eq!(study.accession, MOUSE_ACCESSION);
    assert_eq!(study.organism, "Mus musculus");
    assert_eq!(
        study.availability,
        GeoAvailability::Ready {
            genome: MOUSE_GENOME.into(),
        }
    );
    assert_eq!(study.suggested_group.as_deref(), Some("treatment"));
    assert!(!study.biosample_unavailable);
    assert!(mock.data.biosample_requests.lock().unwrap().is_empty());
    assert_eq!(
        study
            .samples
            .iter()
            .map(|sample| sample.gsm.as_str())
            .collect::<Vec<_>>(),
        MOUSE_COUNTS
            .lines()
            .next()
            .unwrap()
            .split('\t')
            .skip(1)
            .collect::<Vec<_>>()
    );

    let folder: String = client.call(place.create_mouse()).await.unwrap();
    assert!(
        mock.data
            .mouse_annotation_ftp_requested
            .load(Ordering::Relaxed)
    );
    assert!(
        mock.data
            .mouse_annotation_web_requested
            .load(Ordering::Relaxed)
    );
    let analysis = record(&client, &folder).await;
    assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
    assert!(analysis.geo_symbol_package.is_none());
    assert_eq!(analysis.inputs.len(), 3);
    assert!(
        !analysis
            .inputs
            .iter()
            .any(|item| item.role == GuidedInputRole::GeneAnnotation)
    );
    let project = Path::new(&folder);
    assert!(!project.join("data").join(MOUSE_ANNOTATION).exists());
    let counts = input(&analysis, GuidedInputRole::Counts);
    let downloaded = counts.downloaded.as_ref().unwrap();
    assert_eq!(downloaded.accession, MOUSE_ACCESSION);
    assert_eq!(downloaded.genome, MOUSE_GENOME);
    assert!(counts.source.ends_with(MOUSE_COUNTS_URL));
    let local = read_gzip(project.join(&counts.file));
    assert_eq!(
        local
            .lines()
            .next()
            .unwrap()
            .split('\t')
            .collect::<Vec<_>>(),
        [&["GeneID"][..], &MOUSE_TITLES].concat()
    );
    assert!(local.lines().any(|row| row == "20671\t1\t4\t1\t6"));
    for role in [GuidedInputRole::SeriesMatrix, GuidedInputRole::SampleSheet] {
        assert!(project.join(&input(&analysis, role).file).is_file());
    }
    let card: QuickCard = client
        .call(Call::QuickCard { project: folder })
        .await
        .unwrap();
    assert_eq!(card.organism.unwrap().value, "mouse");
    assert_eq!(card.factors.unwrap().value[0].name, "treatment");
}

async fn assert_idle_and_clean(client: &Client, place: &TestPlace, task: &str) {
    let progress: Option<GeoProgress> = client
        .call(Call::GeoProgress { task: task.into() })
        .await
        .unwrap();
    assert!(progress.is_none());
    let remnants: Vec<_> = fs::read_dir(&place.projects)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(
        remnants.is_empty(),
        "unfinished GEO project files: {remnants:?}"
    );
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(trusted.is_empty(), "{trusted:?}");
}

#[tokio::test]
async fn retries_a_refused_download_once_and_names_the_file_if_it_fails() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    mock.data.counts_refusals.store(3, Ordering::Relaxed);
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let refused = client
        .call::<String>(place.create("Refused", None, "refused"))
        .await;
    let expected = format!(
        "Sandhill couldn't download {COUNTS_FILE} from GEO (the server answered 403). Try again in a minute."
    );
    assert!(
        matches!(&refused, Err(ClientError::Remote(message)) if message == &expected),
        "{refused:?}"
    );
    assert_eq!(mock.data.counts_refusals.load(Ordering::Relaxed), 1);
    assert_idle_and_clean(&client, &place, "refused").await;

    let folder: String = client
        .call(place.create("Retried", None, "retried"))
        .await
        .unwrap();
    assert_eq!(mock.data.counts_refusals.load(Ordering::Relaxed), 0);
    let analysis = record(&client, &folder).await;
    check_download(
        input(&analysis, GuidedInputRole::Counts),
        Path::new(&folder),
        COUNTS_URL,
        &mock.data.counts,
    );
}

#[tokio::test]
async fn reports_download_bytes_and_cancels_without_leaving_a_project() {
    let mock = MockGeo::start(AnnotationTransfer::Hold).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "cancel";
    let cancel = async {
        loop {
            let progress: Option<GeoProgress> = client
                .call(Call::GeoProgress { task: task.into() })
                .await
                .unwrap();
            if let Some(progress) = progress
                && progress.stage == GeoStage::Annotation
                && progress.done > 0
            {
                let total = mock.data.annotation.len() as u64;
                assert_eq!(progress.total, Some(total));
                assert!(progress.done <= total / 2, "{progress:?}");
                let stopped: bool = client
                    .call(Call::CancelGeo { task: task.into() })
                    .await
                    .unwrap();
                assert!(stopped);
                mock.data.release.notify_one();
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    let (result, ()) = timeout(Duration::from_secs(15), async {
        tokio::join!(
            client.call::<String>(place.create("Cancelled", Some(GROUP), task)),
            cancel
        )
    })
    .await
    .expect("never saw partial annotation progress or cancellation did not finish");
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if message.starts_with(CANCELLED_ERROR)),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;
}

#[tokio::test]
async fn a_truncated_download_fails_and_cleans_up() {
    let mock = MockGeo::start(AnnotationTransfer::Truncate).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "truncated";
    let result = timeout(
        Duration::from_secs(15),
        client.call::<String>(place.create("Truncated", None, task)),
    )
    .await
    .unwrap();
    assert!(mock.data.annotation_requested.load(Ordering::Relaxed));
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if !message.starts_with(CANCELLED_ERROR)),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;
}

struct AuthorCreate<'a> {
    accession: &'a str,
    name: &'a str,
    group: Option<&'a str>,
    task: &'a str,
    preview: &'a str,
    matches: Vec<GeoAuthorMatch>,
}

async fn read_file(
    client: &Client,
    accession: &str,
    choice: GeoAuthorChoice,
    task: &str,
) -> Result<GeoAuthorPreview, ClientError> {
    client
        .call(Call::GeoPreviewAuthors {
            accession: accession.into(),
            choice,
            task: task.into(),
        })
        .await
}

async fn cancel_geo(client: &Client, task: &str) -> bool {
    client
        .call(Call::CancelGeo { task: task.into() })
        .await
        .unwrap()
}

fn author_file<'a>(study: &'a GeoStudy, name: &str) -> &'a GeoAuthorFile {
    study
        .author_files
        .iter()
        .find(|file| file.name == name)
        .unwrap_or_else(|| panic!("{name} isn't listed: {:?}", study.author_files))
}

fn file_choice(study: &GeoStudy, name: &str) -> GeoAuthorChoice {
    GeoAuthorChoice::File {
        url: author_file(study, name).url.clone(),
    }
}

fn gsms(samples: &[GeoSample]) -> Vec<&str> {
    samples.iter().map(|sample| sample.gsm.as_str()).collect()
}

/// A GEO title as an R-safe sample name.
fn safe(title: &str) -> String {
    title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_') {
                c
            } else {
                '.'
            }
        })
        .collect()
}

/// The authors' column, GSM and GEO title of every GSE337220 sample, as the
/// real GEO pages and count file give them (not in the same order).
fn whole_samples() -> Vec<(String, String, String)> {
    WHOLE_GROUPS
        .iter()
        .flat_map(|(column, first, title)| {
            (1..=3u32).map(move |rep| {
                (
                    format!("{column}{rep}A"),
                    format!("GSM{}", first + rep - 1),
                    format!("{title}_Rep{rep}"),
                )
            })
        })
        .collect()
}

/// GSE196813's columns are `MSKPCa3_siCtrl_1`; GEO's titles `..._Rep1`.
fn feature_samples() -> Vec<(String, String, String)> {
    FEATURE_GROUPS
        .iter()
        .flat_map(|(knockdown, first)| {
            (1..=2u32).map(move |rep| {
                (
                    format!("MSKPCa3_{knockdown}_{rep}"),
                    format!("GSM{}", first + rep - 1),
                    format!("MSKPCa3_{knockdown}_Rep{rep}"),
                )
            })
        })
        .collect()
}

/// What the Guide sends without asking: only the automatic matches.
fn automatic_matches(preview: &GeoAuthorPreview) -> Vec<GeoAuthorMatch> {
    preview
        .columns
        .iter()
        .enumerate()
        .filter_map(|(column, proposed)| {
            let method = proposed.method.filter(|method| method.automatic())?;
            Some(GeoAuthorMatch {
                column,
                gsm: proposed.gsm.clone()?,
                method,
            })
        })
        .collect()
}

/// The user settles every column (apart from `leave_out`): automatic matches
/// stay as proposed, guesses and unmatched columns become the user's own
/// choice. Whatever Sandhill proposed must already be the right sample;
/// pairing columns to GEO's samples by position would not be.
fn confirmed_matches(
    preview: &GeoAuthorPreview,
    truth: &[(String, String, String)],
    leave_out: &[&str],
) -> Vec<GeoAuthorMatch> {
    let mut matches = Vec::new();
    for (column, proposed) in preview.columns.iter().enumerate() {
        let Some((_, gsm, _)) = truth.iter().find(|(name, ..)| *name == proposed.name) else {
            panic!("the preview has an unexpected column {}", proposed.name);
        };
        if leave_out.contains(&proposed.name.as_str()) {
            continue;
        }
        if let Some(found) = &proposed.gsm {
            assert_eq!(
                found, gsm,
                "{} was proposed for the wrong sample",
                proposed.name
            );
        }
        let method = proposed
            .method
            .filter(|method| method.automatic())
            .unwrap_or(GeoMatchMethod::User);
        matches.push(GeoAuthorMatch {
            column,
            gsm: gsm.clone(),
            method,
        });
    }
    matches
}

struct Counts {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Counts {
    fn read(path: impl AsRef<Path>) -> Self {
        let text = fs::read_to_string(path).unwrap();
        let mut lines = text
            .lines()
            .map(|line| line.split('\t').map(str::to_owned).collect::<Vec<String>>());
        let header = lines.next().expect("a header line");
        Self {
            header,
            rows: lines.collect(),
        }
    }

    fn column(&self, name: &str) -> HashMap<&str, &str> {
        let at = self
            .header
            .iter()
            .position(|field| field == name)
            .unwrap_or_else(|| panic!("no {name} column in {:?}", self.header));
        self.rows
            .iter()
            .map(|row| (row[0].as_str(), row[at].as_str()))
            .collect()
    }

    /// The sample columns: not the gene ID and not the symbols.
    fn samples(&self) -> Vec<&str> {
        self.header[1..]
            .iter()
            .map(String::as_str)
            .filter(|name| *name != GEO_SYMBOL_COLUMN)
            .collect()
    }
}

/// One column of a delimited file, by gene ID.
fn source_column(text: &str, separator: char, id: &str, value: &str) -> HashMap<String, String> {
    let mut lines = text.lines();
    let header: Vec<_> = lines.next().unwrap().split(separator).collect();
    let id = header.iter().position(|name| *name == id).unwrap();
    let value = header
        .iter()
        .position(|name| *name == value)
        .unwrap_or_else(|| panic!("no {value} column"));
    lines
        .map(|line| {
            let cells: Vec<_> = line.split(separator).collect();
            (cells[id].to_owned(), cells[value].to_owned())
        })
        .collect()
}

/// An HTSeq file: gene, count, and counter lines (`__no_feature`) below.
fn htseq_column(text: &str) -> HashMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('\t'))
        .filter(|(gene, _)| !gene.starts_with("__"))
        .map(|(gene, count)| (gene.to_owned(), count.to_owned()))
        .collect()
}

/// Every wanted sample column has exactly the authors' numbers, gene by gene.
/// Estimated counts differ from the file's by the rounding.
fn assert_counts(counts: &Counts, expected: &[(String, HashMap<String, String>)], round: bool) {
    let mut wanted: Vec<_> = expected.iter().map(|(name, _)| name.as_str()).collect();
    wanted.sort_unstable();
    let mut found = counts.samples();
    found.sort_unstable();
    assert_eq!(found, wanted);
    for (name, source) in expected {
        assert_eq!(counts.rows.len(), source.len(), "{name}");
        let column = counts.column(name);
        for (gene, original) in source {
            let written = column
                .get(gene.as_str())
                .unwrap_or_else(|| panic!("{gene} is missing from {name}"));
            if round {
                let whole: u32 = written.parse().unwrap_or_else(|_| {
                    panic!("{gene} in {name} is {written}, not a whole number")
                });
                let estimate: f64 = original.parse().unwrap();
                assert!(
                    (f64::from(whole) - estimate).abs() <= 0.5 + 1e-9,
                    "{gene} in {name}: {written} from {original}"
                );
            } else {
                assert_eq!(written, original, "{gene} in {name}");
            }
        }
    }
}

fn read_sheet(path: impl AsRef<Path>) -> (Vec<String>, Vec<Vec<String>>) {
    let counts = Counts::read(path);
    (counts.header, counts.rows)
}

fn assert_recorded(
    authors: &sandhill_proto::GuidedAuthorCounts,
    preview: &GeoAuthorPreview,
    sent: &[GeoAuthorMatch],
) {
    assert_eq!(authors.matches.len(), sent.len());
    for entry in sent {
        let column = &preview.columns[entry.column].name;
        let recorded = authors
            .matches
            .iter()
            .find(|recorded| &recorded.column == column)
            .unwrap_or_else(|| panic!("{column} wasn't recorded"));
        assert_eq!(
            (&recorded.gsm, recorded.method),
            (&entry.gsm, entry.method),
            "{column}"
        );
    }
}

async fn write_report(client: &Client, project: &Path) -> String {
    let report: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: project.to_string_lossy().into_owned(),
            render: false,
        })
        .await
        .unwrap();
    fs::read_to_string(project.join(report.file)).unwrap()
}

/// The report's sentence on how the columns were matched, as it counts them.
fn matching_sentence(matches: &[GeoAuthorMatch]) -> String {
    let mut counts = [0usize; 6];
    for entry in matches {
        counts[match entry.method {
            GeoMatchMethod::Exact => 0,
            GeoMatchMethod::Normalized => 1,
            GeoMatchMethod::SampleFile => 2,
            GeoMatchMethod::Guess => 3,
            GeoMatchMethod::User => 4,
            GeoMatchMethod::Ai => 5,
        }] += 1;
    }
    let labels = [
        "exact",
        "ignoring case and punctuation",
        "from the GEO sample's file",
        "Sandhill suggestions confirmed",
        "chosen by the user",
        "AI suggestions accepted",
    ];
    let parts: Vec<_> = counts
        .into_iter()
        .zip(labels)
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| format!("{label}: {count}"))
        .collect();
    format!(
        "Columns were matched to GEO's samples as listed in the samples sheet ({})",
        parts.join("; ")
    )
}

/// Looks the study up, reads GSE337220's table and settles its columns.
async fn read_whole(
    client: &Client,
    study: &GeoStudy,
    task: &str,
) -> (GeoAuthorPreview, Vec<GeoAuthorMatch>) {
    let preview = read_file(client, WHOLE_STUDY, file_choice(study, WHOLE_FILE), task)
        .await
        .unwrap();
    let matches = confirmed_matches(&preview, &whole_samples(), &[]);
    (preview, matches)
}

async fn create_whole(client: &Client, place: &TestPlace, name: &str, task: &str) -> String {
    let study = lookup(client, WHOLE_STUDY).await;
    let (_, matches) = read_whole(client, &study, task).await;
    client
        .call(place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name,
            group: Some("treatment"),
            task: &format!("{task}-create"),
            preview: task,
            matches,
        }))
        .await
        .unwrap()
}

#[tokio::test]
async fn lookup_lists_the_authors_files_and_samples_without_downloading_them() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;

    let whole = lookup(
        &client,
        "https://www.ncbi.nlm.nih.gov/geo/query/acc.cgi?acc=GSE337220",
    )
    .await;
    assert_eq!(whole.accession, WHOLE_STUDY);
    assert_eq!(whole.organism, "Homo sapiens");
    assert_eq!(whole.availability, GeoAvailability::NoCounts);
    assert_eq!(whole.author_files.len(), 1, "{:?}", whole.author_files);
    let file = author_file(&whole, WHOLE_FILE);
    assert_eq!(file.url, format!("{}{WHOLE_PATH}", mock.origin));
    assert_eq!(file.gsm, None);
    // GEO's download page says "542.7 Kb"; the file's own size isn't asked for.
    assert_eq!(file.bytes, Some(555_725));
    let numbers: Vec<_> = (9850914..=9850931).map(|n| format!("GSM{n}")).collect();
    assert_eq!(gsms(&whole.author_samples), numbers);
    let titles: Vec<_> = whole_samples()
        .into_iter()
        .map(|(_, _, title)| title)
        .collect();
    for sample in &whole.author_samples {
        assert!(titles.contains(&sample.title), "{}", sample.title);
    }
    assert_eq!(whole.author_samples[0].title, "Wildtype_Baseline_Rep1");
    assert_eq!(
        whole.author_samples[0].characteristics["genotype"],
        "Wildtype"
    );
    assert_eq!(
        whole.author_samples[17].characteristics["treatment"],
        "Mechanical strain"
    );

    // A study GEO has counts for still lists its own files, with every sample
    // GEO describes, even if GEO's table were to cover fewer.
    let featured = lookup(&client, FEATURE_STUDY).await;
    assert_eq!(
        featured.availability,
        GeoAvailability::Ready {
            genome: GENOME.into()
        }
    );
    assert_eq!(featured.samples.len(), 10);
    assert_eq!(gsms(&featured.author_samples), gsms(&featured.samples));
    assert_eq!(
        featured.author_files.len(),
        2,
        "{:?}",
        featured.author_files
    );
    let table = author_file(&featured, GSM_FILE);
    assert_eq!(table.url, format!("{}{GSM_PATH}", mock.origin));
    assert_eq!(table.bytes, Some(gzip(GSM_COUNTS).len() as u64));
    let file = author_file(&featured, FEATURE_FILE);
    assert_eq!(file.url, format!("{}{FEATURE_PATH}", mock.origin));
    assert_eq!(file.bytes, Some(5_138_022));

    // Per-sample files come with their GSM, sizes from each sample's folder,
    // and the series' RAW.tar with the size on GEO's download page.
    let rsem = lookup(&client, RSEM_STUDY).await;
    assert_eq!(rsem.organism, "Homo sapiens");
    assert_eq!(rsem.availability, GeoAvailability::NoCounts);
    assert_eq!(rsem.author_files.len(), 7, "{:?}", rsem.author_files);
    for (gsm, name, text) in RSEM_FILES {
        let file = author_file(&rsem, name);
        assert_eq!(file.gsm.as_deref(), Some(gsm));
        assert_eq!(file.bytes, Some(gzip(text).len() as u64), "{name}");
        let path = format!("/geo/samples/{}/{gsm}/suppl/{name}", sample_bucket(gsm));
        assert_eq!(file.url, format!("{}{path}", mock.origin));
    }
    let archive = author_file(&rsem, "GSE252513_RAW.tar");
    assert_eq!(archive.gsm, None);
    assert_eq!(archive.bytes, Some(56_413_389));
    for (study, files) in [(HTSEQ_STUDY, &HTSEQ_FILES), (FPKM_STUDY, &FPKM_FILES)] {
        let listed = lookup(&client, study).await;
        assert_eq!(listed.author_files.len(), 13, "{study}");
        assert_eq!(listed.author_samples.len(), 6, "{study}");
        for (gsm, name, _) in files {
            assert_eq!(author_file(&listed, name).gsm.as_deref(), Some(*gsm));
        }
        author_file(&listed, &format!("{study}_RAW.tar"));
    }

    // Nothing was downloaded to say all that.
    for study in &mock.data.studies {
        for file in &study.files {
            assert_eq!(mock.data.requested(&file.path), 0, "{}", file.path);
        }
    }
}

#[tokio::test]
async fn creates_an_analysis_from_the_authors_whole_study_table() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, WHOLE_STUDY).await;
    assert!(
        study.labels.iter().any(|label| label == "treatment"),
        "{:?}",
        study.labels
    );

    let task = "whole";
    let preview = read_file(&client, WHOLE_STUDY, file_choice(&study, WHOLE_FILE), task)
        .await
        .unwrap();
    assert_eq!(preview.name, WHOLE_FILE);
    assert_eq!(preview.genes, WHOLE_COUNTS.lines().count() - 1);
    assert_eq!(preview.verdict, GeoAuthorVerdict::Raw);
    let header: Vec<_> = WHOLE_COUNTS
        .lines()
        .next()
        .unwrap()
        .split(',')
        .skip(1)
        .collect();
    assert_eq!(
        preview
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        header
    );
    // The file's columns are not in GEO's order and carry other names.
    assert_ne!(header[0], study.author_samples[0].title);
    assert!(
        preview
            .columns
            .iter()
            .all(|column| column.method != Some(GeoMatchMethod::SampleFile))
    );
    let truth = whole_samples();
    let matches = confirmed_matches(&preview, &truth, &[]);
    assert_eq!(matches.len(), 18);
    assert_eq!(mock.data.requested(WHOLE_PATH), 1);

    // One sample claimed twice is refused, and nothing is made. The preview
    // stays for the corrected try.
    let mut twice = matches.clone();
    twice[1].gsm = twice[0].gsm.clone();
    let refused = client
        .call::<String>(place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: "Twice",
            group: None,
            task: "twice",
            preview: task,
            matches: twice,
        }))
        .await;
    assert!(
        matches!(refused, Err(ClientError::Remote(_))),
        "{refused:?}"
    );
    assert!(fs::read_dir(&place.projects).unwrap().next().is_none());

    let folder: String = client
        .call(place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: "Authors counts",
            group: Some("treatment"),
            task: "whole-create",
            preview: task,
            matches: matches.clone(),
        }))
        .await
        .unwrap();
    // The file was read once, for the preview, not again for the analysis.
    assert_eq!(mock.data.requested(WHOLE_PATH), 1);
    let project = Path::new(&folder);
    let analysis = record(&client, &folder).await;
    assert_eq!(analysis.kind, GuidedKind::BulkRnaseq);
    assert!(
        !analysis
            .inputs
            .iter()
            .any(|item| item.role == GuidedInputRole::Counts)
    );
    for item in &analysis.inputs {
        assert!(
            fs::symlink_metadata(project.join(&item.file))
                .unwrap()
                .is_file(),
            "{}",
            item.file
        );
    }
    let status: GuidedInputsStatus = client
        .call(Call::GuidedInputs {
            project: folder.clone(),
        })
        .await
        .unwrap();
    assert!(!status.linked && status.missing.is_empty(), "{status:?}");
    let item = input(&analysis, GuidedInputRole::AuthorCounts);
    assert_eq!(item.file, "data/GSE337220_counts.tsv");
    assert!(item.source.ends_with(WHOLE_PATH), "{}", item.source);
    assert_eq!(
        item.sha256,
        sha256(&fs::read(project.join(&item.file)).unwrap())
    );
    let gz = &mock.data.served(WHOLE_PATH).body;
    let downloaded = item.downloaded.as_ref().unwrap();
    assert_eq!(downloaded.accession, WHOLE_STUDY);
    assert_date(&downloaded.date);
    assert_eq!(downloaded.sha256, sha256(gz));
    let authors = downloaded.authors.as_ref().unwrap();
    assert_eq!(authors.files.len(), 1);
    assert_eq!(authors.files[0].name, WHOLE_FILE);
    assert!(authors.files[0].url.ends_with(WHOLE_PATH));
    assert_eq!(authors.files[0].sha256, sha256(gz));
    assert!(authors.rounded_from.is_none());
    assert!(!authors.gene_symbols);
    assert_recorded(authors, &preview, &matches);
    let matrix = input(&analysis, GuidedInputRole::SeriesMatrix);
    assert_eq!(matrix.file, "data/GSE337220_series_matrix.txt.gz");
    assert!(matrix.source.ends_with(WHOLE_MATRIX_PATH));
    assert_eq!(
        analysis
            .inputs
            .iter()
            .filter(|item| item.role == GuidedInputRole::SeriesMatrix)
            .count(),
        1
    );

    // The analysis' samples are GEO's titles; the numbers are the authors',
    // each under the sample it belongs to.
    let counts = Counts::read(project.join(&item.file));
    assert_eq!(counts.header[0], "EnsemblID");
    let expected: Vec<_> = truth
        .iter()
        .map(|(column, _, title)| (safe(title), source_column(WHOLE_COUNTS, ',', "", column)))
        .collect();
    assert_counts(&counts, &expected, false);

    let sheet = input(&analysis, GuidedInputRole::SampleSheet);
    assert_eq!(sheet.file, "data/GSE337220_samples.tsv");
    let (names, rows) = read_sheet(project.join(&sheet.file));
    assert_eq!(
        &names[..4],
        &["sample", "GSM", "GEO title", "Author column"]
    );
    let treatment = names.iter().position(|name| name == "treatment").unwrap();
    assert_eq!(rows.len(), 18);
    for (column, gsm, title) in &truth {
        let row = rows.iter().find(|row| row[1] == *gsm).unwrap();
        assert_eq!(row[0], safe(title));
        assert_eq!(row[2], *title);
        assert_eq!(row[3], *column);
        let strained = title.contains("Stretch");
        assert_eq!(
            row[treatment],
            if strained {
                "Mechanical strain"
            } else {
                "No treatment"
            }
        );
    }
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let factors = card.factors.unwrap().value;
    assert_eq!(factors.len(), 1);
    let factor = &factors[0];
    assert_eq!(factor.name, "treatment");
    assert_eq!(factor.levels, ["No treatment", "Mechanical strain"]);
    for (_, _, title) in &truth {
        let (_, level) = factor
            .assignments
            .iter()
            .find(|(sample, _)| *sample == safe(title))
            .unwrap();
        assert_eq!(
            level,
            if title.contains("Stretch") {
                "Mechanical strain"
            } else {
                "No treatment"
            }
        );
    }

    let report = write_report(&client, project).await;
    let date = &downloaded.date;
    assert!(
        report.contains(&format!(
            "Raw counts were downloaded from the authors' file on GEO (GSE337220) on {date}."
        )),
        "{report}"
    );
    assert!(report.contains(&matching_sentence(&matches)), "{report}");
    assert!(report.contains(&WHOLE_FILE.replace('_', "\\_")));
    assert!(report.contains(&sha256(gz)));

    // The preview is used up by the analysis it made.
    let again = client
        .call::<String>(place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: "Again",
            group: None,
            task: "again",
            preview: task,
            matches,
        }))
        .await;
    assert!(matches!(again, Err(ClientError::Remote(_))), "{again:?}");
    assert!(!cancel_geo(&client, task).await);
}

#[tokio::test]
async fn geo_writes_selected_factors_in_order_and_skips_constants() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, WHOLE_STUDY).await;

    for (task, wildtype_only) in [("all-genotypes", false), ("only-wildtype", true)] {
        let (_, matches) = read_whole(&client, &study, task).await;
        let mut create = place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: task,
            group: Some("treatment"),
            task: &format!("{task}-create"),
            preview: task,
            matches,
        });
        let Call::GuidedCreateGeo {
            samples, also_use, ..
        } = &mut create
        else {
            unreachable!()
        };
        *also_use = vec!["genotype".into(), "cell line".into()];
        if wildtype_only {
            samples.retain(|gsm| {
                study.author_samples.iter().any(|sample| {
                    sample.gsm == *gsm && sample.group_value("genotype") == Some("Wildtype")
                })
            });
            assert_eq!(samples.len(), 12);
        }

        let project: String = client.call(create).await.unwrap();
        let card: QuickCard = client.call(Call::QuickCard { project }).await.unwrap();
        let factors = card.factors.unwrap().value;
        assert_eq!(factors.len(), if wildtype_only { 1 } else { 2 });
        assert_eq!(factors[0].name, "treatment");
        assert_eq!(factors[0].levels, ["No treatment", "Mechanical strain"]);
        if !wildtype_only {
            let genotype = &factors[1];
            assert_eq!(genotype.name, "genotype");
            assert_eq!(genotype.levels, ["Wildtype", "NOTCH1+/-"]);
            assert_eq!(genotype.assignments.len(), 18);
            for (sample, level) in &genotype.assignments {
                assert_eq!(
                    level,
                    if sample.starts_with("NOTCH1") {
                        "NOTCH1+/-"
                    } else {
                        "Wildtype"
                    }
                );
            }
        }
    }
}

#[tokio::test]
async fn geo_combines_varying_labels_into_one_factor() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, WHOLE_STUDY).await;
    let (_, matches) = read_whole(&client, &study, "combine-preview").await;

    let create = |task: &str, labels: &[&str], wildtype_only| {
        let mut create = place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: task,
            group: None,
            task,
            preview: "combine-preview",
            matches: matches.clone(),
        });
        let Call::GuidedCreateGeo {
            samples,
            also_use,
            combine,
            ..
        } = &mut create
        else {
            unreachable!()
        };
        *also_use = vec!["genotype".into()];
        *combine = labels.iter().map(|&label| label.to_owned()).collect();
        if wildtype_only {
            samples.retain(|gsm| {
                study.author_samples.iter().any(|sample| {
                    sample.gsm == *gsm && sample.group_value("genotype") == Some("Wildtype")
                })
            });
            assert_eq!(samples.len(), 12);
        }
        create
    };

    let labels = ["genotype", "treatment"];
    for (call, expected) in [
        (
            create("one-label", &labels[..1], false),
            "Choose at least two labels to combine.",
        ),
        (
            create("constant-label", &labels, true),
            "The label genotype doesn't vary among the samples being kept.",
        ),
    ] {
        let refused = client.call::<String>(call).await;
        assert!(
            matches!(&refused, Err(ClientError::Remote(message)) if message == expected),
            "{refused:?}"
        );
    }
    assert!(fs::read_dir(&place.projects).unwrap().next().is_none());

    let project: String = client
        .call(create("combined", &labels, false))
        .await
        .unwrap();
    let analysis = record(&client, &project).await;
    let sheet = input(&analysis, GuidedInputRole::SampleSheet);
    let contents = fs::read_to_string(Path::new(&project).join(&sheet.file)).unwrap();
    let header = contents.lines().next().unwrap();
    for label in labels {
        assert!(header.split('\t').any(|col| col == label), "{header}");
    }

    let card: QuickCard = client.call(Call::QuickCard { project }).await.unwrap();
    let factors = card.factors.unwrap().value;
    let [factor] = factors.as_slice() else {
        panic!("expected only the combined factor, got {factors:?}");
    };
    assert_eq!(factor.name, "genotype / treatment");
    assert_eq!(
        factor.levels,
        [
            "Wildtype / No treatment",
            "Wildtype / Mechanical strain",
            "NOTCH1+/- / No treatment",
            "NOTCH1+/- / Mechanical strain",
        ]
    );
    assert_eq!(factor.assignments.len(), 18);
    assert_eq!(
        factor
            .levels
            .iter()
            .map(|group| {
                factor
                    .assignments
                    .iter()
                    .filter(|(_, level)| level == group)
                    .count()
            })
            .collect::<Vec<_>>(),
        [6, 6, 3, 3]
    );
}

#[tokio::test]
async fn featurecounts_columns_are_only_guesses_until_the_user_confirms_them() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, FEATURE_STUDY).await;
    let task = "feature";
    let preview = read_file(
        &client,
        FEATURE_STUDY,
        file_choice(&study, FEATURE_FILE),
        task,
    )
    .await
    .unwrap();
    assert_eq!(preview.name, FEATURE_FILE);
    assert_eq!(preview.genes, FEATURE_COUNTS.lines().count() - 1);
    assert_eq!(preview.verdict, GeoAuthorVerdict::Raw);
    // Its six annotation columns (Chr, Start, End, Strand, Length) aren't samples.
    let header: Vec<_> = FEATURE_COUNTS
        .lines()
        .next()
        .unwrap()
        .split('\t')
        .skip(6)
        .collect();
    assert_eq!(
        preview
            .columns
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        header
    );
    // No column is named like a GEO sample, so nothing is automatic; whatever
    // is proposed is a guess and must be the right one (siYAP and siYAPTAZ
    // are in the opposite order in GEO).
    assert!(
        preview
            .columns
            .iter()
            .all(|column| !column.method.is_some_and(|method| method.automatic())),
        "{:?}",
        preview.columns
    );
    assert!(
        preview
            .columns
            .iter()
            .any(|column| column.method == Some(GeoMatchMethod::Guess)),
        "{:?}",
        preview.columns
    );
    let truth = feature_samples();
    let leave_out = "MSKPCa3_siYAPTAZ_2";
    let matches = confirmed_matches(&preview, &truth, &[leave_out]);
    assert_eq!(matches.len(), 9);
    assert!(
        matches
            .iter()
            .all(|entry| entry.method == GeoMatchMethod::User)
    );

    // Sending a guess as it was never proposed is refused, however plausible.
    if let Some((column, proposed)) = preview
        .columns
        .iter()
        .enumerate()
        .find(|(_, column)| column.method == Some(GeoMatchMethod::Guess))
    {
        let other = truth
            .iter()
            .map(|(_, gsm, _)| gsm)
            .find(|gsm| Some(*gsm) != proposed.gsm.as_ref())
            .unwrap();
        let bad = vec![GeoAuthorMatch {
            column,
            gsm: other.clone(),
            method: GeoMatchMethod::Guess,
        }];
        let refused = client
            .call::<String>(place.create_authors(AuthorCreate {
                accession: FEATURE_STUDY,
                name: "Unproposed",
                group: None,
                task: "unproposed",
                preview: task,
                matches: bad,
            }))
            .await;
        assert!(
            matches!(refused, Err(ClientError::Remote(_))),
            "{refused:?}"
        );
        assert!(fs::read_dir(&place.projects).unwrap().next().is_none());
    }

    let folder: String = client
        .call(place.create_authors(AuthorCreate {
            accession: FEATURE_STUDY,
            name: "Feature counts",
            group: None,
            task: "feature-create",
            preview: task,
            matches: matches.clone(),
        }))
        .await
        .unwrap();
    let project = Path::new(&folder);
    let analysis = record(&client, &folder).await;
    assert!(
        !analysis
            .inputs
            .iter()
            .any(|item| item.role == GuidedInputRole::GeneAnnotation)
    );
    let item = input(&analysis, GuidedInputRole::AuthorCounts);
    assert!(item.source.ends_with(FEATURE_PATH), "{}", item.source);
    let downloaded = item.downloaded.as_ref().unwrap();
    assert_eq!(
        downloaded.sha256,
        sha256(&mock.data.served(FEATURE_PATH).body)
    );
    let authors = downloaded.authors.as_ref().unwrap();
    assert_recorded(authors, &preview, &matches);
    assert!(authors.rounded_from.is_none());
    assert!(!authors.gene_symbols);

    // Nine samples with GEO's titles; the left-out column is nowhere, and
    // version endings stay as written.
    let counts = Counts::read(project.join(&item.file));
    assert_eq!(counts.header[0], "EnsemblID");
    assert!(counts.rows.iter().any(|row| row[0] == "ENSG00000225972.1"));
    let kept: Vec<_> = truth
        .iter()
        .filter(|(column, ..)| column != leave_out)
        .collect();
    let expected: Vec<_> = kept
        .iter()
        .map(|(column, _, title)| {
            (
                safe(title),
                source_column(FEATURE_COUNTS, '\t', "Geneid", column),
            )
        })
        .collect();
    assert_counts(&counts, &expected, false);
    let sheet = input(&analysis, GuidedInputRole::SampleSheet);
    let (names, rows) = read_sheet(project.join(&sheet.file));
    assert_eq!(
        &names[..4],
        &["sample", "GSM", "GEO title", "Author column"]
    );
    assert_eq!(rows.len(), 9);
    for (column, gsm, title) in &kept {
        let row = rows.iter().find(|row| row[1] == *gsm).unwrap();
        assert_eq!((&row[0], &row[2], &row[3]), (&safe(title), title, column));
    }
    assert!(rows.iter().all(|row| row[1] != "GSM5901358"));
    let report = write_report(&client, project).await;
    assert!(
        report.contains("Raw counts were downloaded from the authors' file on GEO (GSE196813) on")
    );
    assert!(report.contains(&matching_sentence(&matches)), "{report}");
}

#[tokio::test]
async fn a_table_headed_by_gsm_numbers_matches_every_column_exactly() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, FEATURE_STUDY).await;
    let task = "gsm-headed";
    let preview = read_file(&client, FEATURE_STUDY, file_choice(&study, GSM_FILE), task)
        .await
        .unwrap();
    assert_eq!(preview.genes, GSM_COUNTS.lines().count() - 1);
    assert_eq!(preview.verdict, GeoAuthorVerdict::Raw);
    assert_eq!(preview.columns.len(), 10);
    // Each column is a GSM number, so nothing is left to ask the user.
    for column in &preview.columns {
        assert_eq!(column.gsm.as_deref(), Some(column.name.as_str()));
        assert!(
            column.method.is_some_and(|method| method.automatic()),
            "{column:?}"
        );
    }
    let matches = automatic_matches(&preview);
    assert_eq!(matches.len(), 10);
    let folder: String = client
        .call(place.create_authors(AuthorCreate {
            accession: FEATURE_STUDY,
            name: "GSM headed",
            group: None,
            task: "gsm-headed-create",
            preview: task,
            matches: matches.clone(),
        }))
        .await
        .unwrap();
    let project = Path::new(&folder);
    let analysis = record(&client, &folder).await;
    let item = input(&analysis, GuidedInputRole::AuthorCounts);
    let downloaded = item.downloaded.as_ref().unwrap();
    assert_eq!(downloaded.sha256, sha256(&mock.data.served(GSM_PATH).body));
    let authors = downloaded.authors.as_ref().unwrap();
    assert_recorded(authors, &preview, &matches);
    let counts = Counts::read(project.join(&item.file));
    // NCBI Gene IDs are whole numbers.
    assert_eq!(counts.header[0], "GeneID");
    let expected: Vec<_> = feature_samples()
        .into_iter()
        .map(|(_, gsm, title)| {
            (
                safe(&title),
                source_column(GSM_COUNTS, '\t', "GeneID", &gsm),
            )
        })
        .collect();
    assert_counts(&counts, &expected, false);
    let report = write_report(&client, project).await;
    assert!(report.contains(&matching_sentence(&matches)), "{report}");
}

#[tokio::test]
async fn per_sample_rsem_counts_are_rounded_whether_read_from_files_or_the_archive() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, RSEM_STUDY).await;
    let genes = RSEM_FILES[0].2.lines().count() - 1;
    let expected: Vec<_> = RSEM_FILES
        .iter()
        .zip(RSEM_TITLES)
        .map(|((_, _, text), title)| {
            (
                safe(title),
                source_column(text, '\t', "gene_id", "expected_count"),
            )
        })
        .collect();

    let per_sample = read_file(
        &client,
        RSEM_STUDY,
        GeoAuthorChoice::PerSample,
        "rsem-files",
    )
    .await
    .unwrap();
    let archive = read_file(
        &client,
        RSEM_STUDY,
        file_choice(&study, "GSE252513_RAW.tar"),
        "rsem-tar",
    )
    .await
    .unwrap();
    for preview in [&per_sample, &archive] {
        assert_eq!(
            preview.verdict,
            GeoAuthorVerdict::Estimated {
                tool: "RSEM".into()
            }
        );
        assert_eq!(preview.genes, genes);
        assert_eq!(preview.columns.len(), 6);
        // The sample's number is in its file's name or GEO's list, never a guess.
        for (column, (gsm, ..)) in preview.columns.iter().zip(RSEM_FILES) {
            assert_eq!(column.gsm.as_deref(), Some(gsm), "{}", column.name);
            assert_eq!(column.method, Some(GeoMatchMethod::SampleFile));
        }
    }
    assert_eq!(archive.name, "GSE252513_RAW.tar");

    for (preview, task, name, from_archive) in [
        (&per_sample, "rsem-files", "RSEM files", false),
        (&archive, "rsem-tar", "RSEM archive", true),
    ] {
        let matches = automatic_matches(preview);
        assert_eq!(matches.len(), 6);
        let folder: String = client
            .call(place.create_authors(AuthorCreate {
                accession: RSEM_STUDY,
                name,
                group: None,
                task: &format!("{task}-create"),
                preview: task,
                matches: matches.clone(),
            }))
            .await
            .unwrap();
        let project = Path::new(&folder);
        let analysis = record(&client, &folder).await;
        let item = input(&analysis, GuidedInputRole::AuthorCounts);
        let counts = Counts::read(project.join(&item.file));
        assert_eq!(counts.header[0], "EnsemblID");
        assert_counts(&counts, &expected, true);
        let downloaded = item.downloaded.as_ref().unwrap();
        let authors = downloaded.authors.as_ref().unwrap();
        assert_eq!(authors.rounded_from.as_deref(), Some("RSEM"));
        assert_recorded(authors, preview, &matches);
        if from_archive {
            let tar = &mock
                .data
                .served("/geo/series/GSE252nnn/GSE252513/suppl/GSE252513_RAW.tar")
                .body;
            assert_eq!(authors.files.len(), 1);
            assert_eq!(authors.files[0].name, "GSE252513_RAW.tar");
            assert_eq!(authors.files[0].sha256, sha256(tar));
            assert_eq!(downloaded.sha256, sha256(tar));
        } else {
            // A set of files has no one checksum; each file keeps its own.
            assert!(downloaded.sha256.is_empty());
            assert_eq!(authors.files.len(), 6);
            for (gsm, name, _) in RSEM_FILES {
                let path = format!("/geo/samples/{}/{gsm}/suppl/{name}", sample_bucket(gsm));
                let file = authors.files.iter().find(|file| file.name == name).unwrap();
                assert!(file.url.ends_with(&path), "{}", file.url);
                assert_eq!(file.sha256, sha256(&mock.data.served(&path).body));
            }
        }
        let sheet = input(&analysis, GuidedInputRole::SampleSheet);
        let (names, rows) = read_sheet(project.join(&sheet.file));
        assert_eq!(
            &names[..4],
            &["sample", "GSM", "GEO title", "Author column"]
        );
        for ((gsm, ..), title) in RSEM_FILES.iter().zip(RSEM_TITLES) {
            let row = rows.iter().find(|row| row[1] == *gsm).unwrap();
            assert_eq!((&row[0], &row[2]), (&safe(title), &title.to_owned()));
        }
        let report = write_report(&client, project).await;
        let date = &downloaded.date;
        assert!(
            report.contains(&format!(
                "downloaded from the authors' {} on GEO (GSE252513) on {date}. RSEM estimated counts were rounded to whole numbers before analysis.",
                if from_archive { "file" } else { "files" }
            )),
            "{report}"
        );
        assert!(
            report.contains("Estimated counts were downloaded"),
            "{report}"
        );
        assert!(report.contains(&matching_sentence(&matches)), "{report}");
    }

    // Each file crossed the network once, for its preview and its analysis.
    for (_, name, _) in RSEM_FILES {
        let gsm = name.split('_').next().unwrap();
        let path = format!("/geo/samples/{}/{gsm}/suppl/{name}", sample_bucket(gsm));
        assert_eq!(mock.data.requested(&path), 1, "{path}");
    }
    assert_eq!(
        mock.data
            .requested("/geo/series/GSE252nnn/GSE252513/suppl/GSE252513_RAW.tar"),
        1
    );
}

#[tokio::test]
async fn per_sample_htseq_counts_lose_their_summary_lines() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, HTSEQ_STUDY).await;
    // GEO has its own counts for this study too; the authors' are chosen.
    assert!(matches!(study.availability, GeoAvailability::Ready { .. }));
    let genes = HTSEQ_FILES[0]
        .2
        .lines()
        .filter(|line| !line.starts_with("__"))
        .count();
    assert!(genes < HTSEQ_FILES[0].2.lines().count());

    let ambiguous = read_file(
        &client,
        HTSEQ_STUDY,
        GeoAuthorChoice::PerSample,
        "htseq-ambiguous",
    )
    .await
    .unwrap_err();
    assert!(
        ambiguous.to_string().contains("one per sample"),
        "{ambiguous}"
    );

    let per_sample = read_file(
        &client,
        HTSEQ_STUDY,
        GeoAuthorChoice::PerSampleFiles {
            urls: HTSEQ_FILES
                .iter()
                .map(|(_, name, _)| author_file(&study, name).url.clone())
                .collect(),
        },
        "htseq-files",
    )
    .await
    .unwrap();
    let archive = read_file(
        &client,
        HTSEQ_STUDY,
        file_choice(&study, "GSE159334_RAW.tar"),
        "htseq-tar",
    )
    .await
    .unwrap();
    for preview in [&per_sample, &archive] {
        assert_eq!(preview.verdict, GeoAuthorVerdict::Raw);
        assert_eq!(preview.genes, genes);
        assert_eq!(preview.columns.len(), 6);
        for (column, (gsm, ..)) in preview.columns.iter().zip(HTSEQ_FILES) {
            assert_eq!(column.gsm.as_deref(), Some(gsm), "{}", column.name);
            assert_eq!(column.method, Some(GeoMatchMethod::SampleFile));
        }
    }

    let matches = automatic_matches(&per_sample);
    let folder: String = client
        .call(place.create_authors(AuthorCreate {
            accession: HTSEQ_STUDY,
            name: "HTSeq files",
            group: None,
            task: "htseq-create",
            preview: "htseq-files",
            matches: matches.clone(),
        }))
        .await
        .unwrap();
    let project = Path::new(&folder);
    let analysis = record(&client, &folder).await;
    let item = input(&analysis, GuidedInputRole::AuthorCounts);
    let counts = Counts::read(project.join(&item.file));
    // HTSeq names its genes by symbol.
    assert_eq!(counts.header[0], "Symbol");
    assert!(counts.rows.iter().all(|row| !row[0].starts_with("__")));
    assert_eq!(counts.rows.len(), genes);
    let expected: Vec<_> = HTSEQ_FILES
        .iter()
        .zip(HTSEQ_TITLES)
        .map(|((_, _, text), title)| (safe(title), htseq_column(text)))
        .collect();
    assert_counts(&counts, &expected, false);
    let authors = item.downloaded.as_ref().unwrap().authors.as_ref().unwrap();
    assert!(authors.rounded_from.is_none());
    assert_recorded(authors, &per_sample, &matches);

    // The archive gives the same table.
    let folder: String = client
        .call(place.create_authors(AuthorCreate {
            accession: HTSEQ_STUDY,
            name: "HTSeq archive",
            group: None,
            task: "htseq-tar-create",
            preview: "htseq-tar",
            matches: automatic_matches(&archive),
        }))
        .await
        .unwrap();
    let analysis = record(&client, &folder).await;
    let item = input(&analysis, GuidedInputRole::AuthorCounts);
    assert_counts(
        &Counts::read(Path::new(&folder).join(&item.file)),
        &expected,
        false,
    );
}

#[tokio::test]
async fn fpkm_files_are_refused_and_nothing_is_kept() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, FPKM_STUDY).await;
    let per_sample = read_file(
        &client,
        FPKM_STUDY,
        GeoAuthorChoice::PerSampleFiles {
            urls: FPKM_FILES
                .iter()
                .map(|(_, name, _)| author_file(&study, name).url.clone())
                .collect(),
        },
        "fpkm-files",
    )
    .await
    .unwrap();
    let archive = read_file(
        &client,
        FPKM_STUDY,
        file_choice(&study, "GSE162734_RAW.tar"),
        "fpkm-tar",
    )
    .await
    .unwrap();
    for (preview, task) in [(&per_sample, "fpkm-files"), (&archive, "fpkm-tar")] {
        let GeoAuthorVerdict::Refused { reason } = &preview.verdict else {
            panic!("FPKM was accepted: {:?}", preview.verdict);
        };
        assert!(reason.contains("FPKM"), "{reason}");
        assert!(reason.contains("raw counts"), "{reason}");
        // A refused preview is not kept for a later analysis.
        assert!(!cancel_geo(&client, task).await);
        let refused = client
            .call::<String>(place.create_authors(AuthorCreate {
                accession: FPKM_STUDY,
                name: "FPKM",
                group: None,
                task: &format!("{task}-create"),
                preview: task,
                matches: automatic_matches(preview),
            }))
            .await;
        assert!(
            matches!(refused, Err(ClientError::Remote(_))),
            "{refused:?}"
        );
    }
    assert!(fs::read_dir(&place.projects).unwrap().next().is_none());
    let trusted: Vec<TrustedFolder> = client.call(Call::ListTrustedFolders).await.unwrap();
    assert!(trusted.is_empty(), "{trusted:?}");
}

#[tokio::test]
async fn cancels_an_authors_download_and_discards_an_unused_preview() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    *mock.data.hold.lock().unwrap() = Some(WHOLE_PATH.to_owned());
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, WHOLE_STUDY).await;
    let choice = file_choice(&study, WHOLE_FILE);
    let task = "cancel-authors";
    let total = mock.data.served(WHOLE_PATH).body.len() as u64;
    let cancel = async {
        loop {
            let progress: Option<GeoProgress> = client
                .call(Call::GeoProgress { task: task.into() })
                .await
                .unwrap();
            if let Some(progress) = progress
                && progress.stage == GeoStage::Counts
                && progress.done > 0
            {
                assert_eq!(progress.total, Some(total));
                assert!(progress.done <= total / 2, "{progress:?}");
                assert!(cancel_geo(&client, task).await);
                mock.data.author_release.notify_one();
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    let (result, ()) = timeout(Duration::from_secs(15), async {
        tokio::join!(
            read_file(&client, WHOLE_STUDY, choice.clone(), task),
            cancel
        )
    })
    .await
    .expect("never saw partial download progress or cancellation did not finish");
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if message.starts_with(CANCELLED_ERROR)),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;

    // A preview nobody is going to use is thrown away with Cancel.
    *mock.data.hold.lock().unwrap() = None;
    let kept = "kept-preview";
    let preview = read_file(&client, WHOLE_STUDY, choice, kept).await.unwrap();
    let matches = confirmed_matches(&preview, &whole_samples(), &[]);
    assert!(cancel_geo(&client, kept).await);
    assert!(!cancel_geo(&client, kept).await);
    let discarded = client
        .call::<String>(place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: "Discarded",
            group: None,
            task: "discarded",
            preview: kept,
            matches,
        }))
        .await;
    assert!(
        matches!(discarded, Err(ClientError::Remote(_))),
        "{discarded:?}"
    );
    assert_idle_and_clean(&client, &place, "discarded").await;
}

struct RKernel {
    libraries: std::ffi::OsString,
    has_deseq2: bool,
    has_mouse_symbols: bool,
}

/// Reads installed libraries without giving R the real home for profiles,
/// caches or state. Installs nothing and skips if the R runtime is missing.
async fn r_kernel(home: &Path) -> Option<RKernel> {
    r_kernel_with_mouse_symbols(home, false).await
}

async fn r_kernel_with_mouse_symbols(home: &Path, check_mouse_symbols: bool) -> Option<RKernel> {
    let rscript = std::env::var_os("SANDHILL_TEST_RSCRIPT").map_or_else(
        || {
            let brew = PathBuf::from("/opt/homebrew/bin/Rscript");
            if brew.is_file() {
                brew
            } else {
                PathBuf::from("Rscript")
            }
        },
        PathBuf::from,
    );
    let details = home_command(&rscript, home)
        .args([
            "--vanilla",
            "-e",
            "writeLines(c(file.path(R.home('bin'), 'R'), Sys.getenv('R_LIBS_USER')))",
        ])
        .output()
        .await;
    let details = match details {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!(
                "skipping the GEO R analysis: cannot find {}",
                rscript.display()
            );
            return None;
        }
        Err(error) => panic!("cannot run {}: {error}", rscript.display()),
    };
    assert!(
        details.status.success(),
        "{}",
        String::from_utf8_lossy(&details.stderr)
    );
    let stdout = String::from_utf8(details.stdout).unwrap();
    let mut lines = stdout.lines();
    let r = lines.next().unwrap();
    let real_home = std::env::var_os("HOME").map(PathBuf::from);
    let libraries = std::env::join_paths(std::env::split_paths(lines.next().unwrap_or("")).map(
        |path| {
            if let (Some(real), Ok(relative)) = (&real_home, path.strip_prefix(home)) {
                real.join(relative)
            } else {
                path
            }
        },
    ))
    .unwrap();
    let missing = home_command(&rscript, home)
        .env("R_LIBS_USER", &libraries)
        .args([
            "--vanilla",
            "-e",
            r"cat(Filter(function(p) !requireNamespace(p, quietly = TRUE), commandArgs(trailingOnly = TRUE)), sep = '\n')",
            "IRkernel",
            "jsonlite",
            "DESeq2",
        ])
        .args(check_mouse_symbols.then_some(["AnnotationDbi", MOUSE_PACKAGE]).into_iter().flatten())
        .output()
        .await
        .unwrap();
    assert!(
        missing.status.success(),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
    let absent = String::from_utf8(missing.stdout).unwrap();
    let missing_core: Vec<_> = absent
        .lines()
        .filter(|name| matches!(*name, "IRkernel" | "jsonlite"))
        .collect();
    if !missing_core.is_empty() {
        eprintln!(
            "skipping the GEO R analysis: R lacks {}",
            missing_core.join(", ")
        );
        return None;
    }
    let spec = home.join("jupyter/kernels/ir");
    fs::create_dir_all(&spec).unwrap();
    fs::write(spec.join("kernel.json"), serde_json::json!({
        "argv": [r, "--vanilla", "--slave", "-e", "IRkernel::main()", "--args", "{connection_file}"],
        "display_name": "R",
        "language": "R",
    }).to_string()).unwrap();
    Some(RKernel {
        libraries,
        has_deseq2: !absent.lines().any(|name| name == "DESeq2"),
        has_mouse_symbols: check_mouse_symbols
            && !absent
                .lines()
                .any(|name| name == "AnnotationDbi" || name == MOUSE_PACKAGE),
    })
}

#[tokio::test]
async fn geo_counts_go_through_quality_and_changed_genes_with_ncbi_symbols() {
    let place = TestPlace::new();
    let Some(r) = r_kernel(&place.home).await else {
        return;
    };
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    mock.data.counts_refusals.store(1, Ordering::Relaxed);
    let (_daemon, client) = place.start(Some(&mock), Some(&r.libraries)).await;
    let folder: String = client
        .call(place.create("GEO in R", Some(GEO_TITLE_GROUP), "geo-r"))
        .await
        .unwrap();
    check_r_steps(&client, &folder, &r).await;
}

#[tokio::test]
async fn mouse_geo_counts_use_installed_entrez_symbols_and_report_the_package() {
    if !mouse_checks_enabled() {
        return;
    }
    let place = TestPlace::new();
    let Some(r) = r_kernel_with_mouse_symbols(&place.home, true).await else {
        return;
    };
    let mock = MockGeo::with_studies(AnnotationTransfer::Complete, vec![mouse_study()]).await;
    let (_daemon, client) = place.start(Some(&mock), Some(&r.libraries)).await;
    let folder: String = client.call(place.create_mouse()).await.unwrap();
    let analysis = record(&client, &folder).await;
    let counts = input(&analysis, GuidedInputRole::Counts);
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.clone()),
            project: Some(folder.clone()),
        })
        .await
        .unwrap();
    let run = |request| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.clone(),
            request,
            guided_step: None,
        })
    };
    let load = |organism: Option<&str>| {
        run(QuickRequest::LoadGeoCounts {
            file: counts.file.clone(),
            annotation: None,
            name: "counts".into(),
            fallback_organism: organism.map(str::to_owned),
        })
    };
    let plain = load(None).await.unwrap();
    assert!(plain.facts["column"].is_null());
    assert!(plain.facts["package"].is_null());
    let table = plain.table.unwrap();
    assert_eq!(table.recognition.kind, QuickTableKind::Counts);
    assert_eq!(table.recognition.gene.as_deref(), Some("GeneID"));
    assert_eq!(table.recognition.gene_ids, Some(GeneIds::Entrez));
    assert_eq!(table.recognition.samples, MOUSE_TITLES);
    assert_eq!(table.columns.len(), MOUSE_TITLES.len() + 1);
    assert!(record(&client, &folder).await.geo_symbol_package.is_none());

    let loaded = load(Some("mouse")).await.unwrap();
    let with_symbols = loaded.table.unwrap();
    let source = record(&client, &folder).await.geo_symbol_package;
    if !r.has_mouse_symbols {
        assert_eq!(with_symbols, table);
        assert!(loaded.facts["column"].is_null());
        assert!(loaded.facts["package"].is_null());
        assert!(source.is_none());
        eprintln!("skipping mouse GEO symbol mapping: R lacks AnnotationDbi or {MOUSE_PACKAGE}");
        return;
    }

    assert_eq!(loaded.facts["column"], GEO_SYMBOL_COLUMN);
    assert_eq!(loaded.facts["package"], MOUSE_PACKAGE);
    assert_eq!(with_symbols.recognition, table.recognition);
    assert_eq!(with_symbols.rows, table.rows);
    assert_eq!(with_symbols.columns[0].name, GEO_SYMBOL_COLUMN);
    assert_eq!(with_symbols.columns[1].name, "GeneID");
    let pairs = run(QuickRequest::Pairs {
        table: "counts".into(),
        key: "GeneID".into(),
        value: GEO_SYMBOL_COLUMN.into(),
    })
    .await
    .unwrap();
    assert!(
        pairs
            .pairs
            .iter()
            .any(|(id, symbol)| id == "20671" && symbol == "Sox17"),
        "the mouse Entrez ID 20671 should map to Sox17"
    );
    assert_eq!(source.as_deref(), Some(MOUSE_PACKAGE));

    let report: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: folder.clone(),
            render: false,
        })
        .await
        .unwrap();
    let report = fs::read_to_string(Path::new(&folder).join(report.file)).unwrap();
    assert!(report.contains(&format!(
        "Gene symbols were mapped from NCBI Gene IDs using the Bioconductor package `{MOUSE_PACKAGE}`."
    )));
    assert!(!report.contains("Gene symbols came from GEO's gene annotation"));
}

async fn check_r_steps(client: &Client, folder: &str, r: &RKernel) {
    let analysis = record(client, folder).await;
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.to_owned()),
            project: Some(folder.to_owned()),
        })
        .await
        .unwrap();
    let run = |request| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.to_owned(),
            request,
            guided_step: None,
        })
    };
    let loaded = run(QuickRequest::LoadGeoCounts {
        file: input(&analysis, GuidedInputRole::Counts).file.clone(),
        annotation: Some(
            input(&analysis, GuidedInputRole::GeneAnnotation)
                .file
                .clone(),
        ),
        name: "counts".into(),
        fallback_organism: None,
    })
    .await
    .unwrap()
    .table
    .unwrap();
    assert_eq!(loaded.recognition.kind, QuickTableKind::Counts);
    assert_eq!(loaded.recognition.samples, TITLES);
    assert_eq!(loaded.columns[0].name, GEO_SYMBOL_COLUMN);
    assert_eq!(loaded.columns[1].name, "GeneID");

    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.to_owned(),
        })
        .await
        .unwrap();
    let geo_factors = card.factors.unwrap().value;
    let [tissue] = geo_factors.as_slice() else {
        panic!("{geo_factors:?}")
    };
    let samples = loaded.recognition.samples;
    let quality = run(QuickRequest::Quality {
        table: "counts".into(),
        settings: Box::new(QuickSettings {
            samples: samples.clone(),
            values: Some(QuickValues::Counts),
            groups: tissue.assignments.clone(),
            group_levels: tissue.levels.clone(),
            group_name: Some(tissue.name.clone()),
            ..QuickSettings::default()
        }),
    })
    .await
    .unwrap();
    let libraries = quality.facts["libraries"].as_array().unwrap();
    assert_eq!(libraries.len(), TITLES.len());
    for (readout, sample) in libraries.iter().zip(TITLES) {
        assert_eq!(readout["sample"], sample);
        assert!(readout["millions"].as_f64().unwrap() > 0.0);
    }
    if !r.has_deseq2 {
        eprintln!("skipping GEO changed genes: R lacks DESeq2");
        return;
    }

    let (higher, lower) = match tissue.name.as_str() {
        GEO_TITLE_GROUP => {
            assert_eq!(tissue.levels, ["control", "GBM"]);
            ("GBM", "control")
        }
        GEO_SOURCE_NAME => {
            assert_eq!(tissue.levels, [BRAIN_CONTROL, GLIOBLASTOMA]);
            (GLIOBLASTOMA, BRAIN_CONTROL)
        }
        _ => (GBM, CONTROL),
    };
    let diff = run(QuickRequest::Differential {
        table: "counts".into(),
        settings: Box::new(QuickDeSettings {
            fragments: false,
            chip: false,
            method: QuickDeMethod::Deseq2,
            design: QuickDeDesign {
                formula: format!("~ `{}`", tissue.name),
                factors: vec![tissue.clone()],
                numeric: None,
                combined: None,
            },
            reduced: None,
            batch: QuickDeBatch::None,
            shrink: false,
            quality_weights: false,
            low_expression: None,
            gene: "GeneID".into(),
            label: Some(GEO_SYMBOL_COLUMN.into()),
            samples,
            cutoffs: QuickCutoffs::default(),
            outputs: vec![QuickDeOutput {
                name: "gbm_vs_control".into(),
                comparison: QuickComparison {
                    higher: higher.into(),
                    lower: lower.into(),
                },
                contrast: QuickDeContrast::Levels {
                    factor: tissue.name.clone(),
                    higher: higher.into(),
                    lower: lower.into(),
                    at: vec![],
                },
            }],
            normalized: "normalized".into(),
            directory: "results".into(),
            library_sizes: None,
            normalise: None,
            annotation_file: None,
        }),
    })
    .await
    .unwrap();
    let result = diff
        .differential
        .iter()
        .find(|result| result.table.name == "gbm_vs_control")
        .expect("the differential results table");
    assert_eq!(result.label.as_deref(), Some(GEO_SYMBOL_COLUMN));
    assert!(result.table.rows > 0);
    let csv = fs::read_to_string(Path::new(folder).join(&result.table.file)).unwrap();
    assert!(
        csv.lines()
            .any(|row| row.contains("653635") && row.contains("WASH7P")),
        "NCBI's WASH7P symbol was not in the results"
    );
}

#[tokio::test]
async fn live_geo_lookup_and_download() {
    if std::env::var("SANDHILL_GEO_LIVE").as_deref() != Ok("1") {
        eprintln!("skipping live GEO: set SANDHILL_GEO_LIVE=1 to download from NCBI");
        return;
    }
    let place = TestPlace::new();
    let r = r_kernel(&place.home).await;
    let (_daemon, client) = place
        .start(None, r.as_ref().map(|r| r.libraries.as_os_str()))
        .await;
    let study = lookup(&client, ACCESSION).await;
    assert_eq!(
        study.availability,
        GeoAvailability::Ready {
            genome: GENOME.into()
        }
    );
    assert!(!study.biosample_unavailable);
    assert_suggested_names(&study);
    assert!(
        KEPT.iter()
            .all(|gsm| study.samples.iter().any(|sample| sample.gsm == *gsm))
    );
    assert_eq!(
        lookup(&client, "GSE2553").await.availability,
        GeoAvailability::NoCounts
    );
    assert!(matches!(
        lookup(&client, "GSE10143").await.availability,
        GeoAvailability::SuperSeries { .. }
    ));
    let folder: String = client
        .call(place.create("Live GEO", study.suggested_group.as_deref(), "live"))
        .await
        .unwrap();
    let record = record(&client, &folder).await;
    let item = input(&record, GuidedInputRole::Counts);
    assert!(
        item.source.starts_with("https://ftp.ncbi.nlm.nih.gov/"),
        "{}",
        item.source
    );
    let counts = read_gzip(Path::new(&folder).join(&item.file));
    assert_eq!(
        counts.lines().next().unwrap().split('\t').count(),
        KEPT.len() + 1
    );
    assert!(counts.lines().count() > COUNTS.lines().count());
    for role in [
        GuidedInputRole::SeriesMatrix,
        GuidedInputRole::GeneAnnotation,
    ] {
        let downloaded = input(&record, role);
        assert!(
            fs::metadata(Path::new(&folder).join(&downloaded.file))
                .unwrap()
                .len()
                > 0
        );
        assert_eq!(downloaded.downloaded.as_ref().unwrap().genome, GENOME);
    }
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.clone(),
        })
        .await
        .unwrap();
    let factor = &card.factors.as_ref().unwrap().value[0];
    assert_eq!(factor.name, GEO_SOURCE_NAME);
    assert_eq!(factor.levels, [BRAIN_CONTROL, GLIOBLASTOMA]);
    if let Some(r) = r {
        check_r_steps(&client, &folder, &r).await;
    }
}

/// Quality check and Find Changed Genes on the authors' counts, which have
/// GEO sample names and Ensembl IDs and no symbols.
async fn check_author_r_steps(client: &Client, folder: &str, r: &RKernel) {
    let analysis = record(client, folder).await;
    let counts = input(&analysis, GuidedInputRole::AuthorCounts).file.clone();
    let session: SessionInfo = client
        .call(Call::StartSession {
            kernel: "ir".into(),
            cwd: Some(folder.to_owned()),
            project: Some(folder.to_owned()),
        })
        .await
        .unwrap();
    let run = |request| {
        client.call::<QuickResult>(Call::QuickRun {
            session: session.id.clone(),
            project: folder.to_owned(),
            request,
            guided_step: None,
        })
    };
    let loaded = run(QuickRequest::Load {
        file: counts,
        sheet: None,
        name: "counts".into(),
    })
    .await
    .unwrap()
    .table
    .unwrap();
    assert_eq!(loaded.recognition.kind, QuickTableKind::Counts);
    assert_eq!(loaded.recognition.gene.as_deref(), Some("EnsemblID"));
    assert_eq!(loaded.recognition.gene_ids, Some(GeneIds::Ensembl));
    let mut wanted: Vec<_> = whole_samples()
        .into_iter()
        .map(|(_, _, title)| safe(&title))
        .collect();
    wanted.sort_unstable();
    let mut samples = loaded.recognition.samples.clone();
    samples.sort_unstable();
    assert_eq!(samples, wanted);

    let card: QuickCard = client
        .call(Call::QuickCard {
            project: folder.to_owned(),
        })
        .await
        .unwrap();
    let factors = card.factors.unwrap().value;
    let [treatment] = factors.as_slice() else {
        panic!("{factors:?}")
    };
    assert_eq!(treatment.name, "treatment");
    let quality = run(QuickRequest::Quality {
        table: "counts".into(),
        settings: Box::new(QuickSettings {
            samples: loaded.recognition.samples.clone(),
            values: Some(QuickValues::Counts),
            groups: treatment.assignments.clone(),
            group_levels: treatment.levels.clone(),
            group_name: Some(treatment.name.clone()),
            ..QuickSettings::default()
        }),
    })
    .await
    .unwrap();
    let libraries = quality.facts["libraries"].as_array().unwrap();
    assert_eq!(libraries.len(), wanted.len());
    for readout in libraries {
        let sample = readout["sample"].as_str().unwrap();
        assert!(wanted.iter().any(|name| name == sample), "{sample}");
        assert!(readout["millions"].as_f64().unwrap() > 0.0);
    }
    if !r.has_deseq2 {
        eprintln!("skipping the authors' changed genes: R lacks DESeq2");
        return;
    }

    let (higher, lower) = ("Mechanical strain", "No treatment");
    assert!(
        treatment
            .levels
            .iter()
            .all(|level| level == higher || level == lower),
        "{:?}",
        treatment.levels
    );
    let diff = run(QuickRequest::Differential {
        table: "counts".into(),
        settings: Box::new(QuickDeSettings {
            fragments: false,
            chip: false,
            method: QuickDeMethod::Deseq2,
            design: QuickDeDesign {
                formula: format!("~ `{}`", treatment.name),
                factors: vec![treatment.clone()],
                numeric: None,
                combined: None,
            },
            reduced: None,
            batch: QuickDeBatch::None,
            shrink: false,
            quality_weights: false,
            low_expression: None,
            gene: "EnsemblID".into(),
            label: None,
            samples: loaded.recognition.samples,
            cutoffs: QuickCutoffs::default(),
            outputs: vec![QuickDeOutput {
                name: "strain_vs_baseline".into(),
                comparison: QuickComparison {
                    higher: higher.into(),
                    lower: lower.into(),
                },
                contrast: QuickDeContrast::Levels {
                    factor: treatment.name.clone(),
                    higher: higher.into(),
                    lower: lower.into(),
                    at: vec![],
                },
            }],
            normalized: "normalized".into(),
            directory: "results".into(),
            library_sizes: None,
            normalise: None,
            annotation_file: None,
        }),
    })
    .await
    .unwrap();
    let result = diff
        .differential
        .iter()
        .find(|result| result.table.name == "strain_vs_baseline")
        .expect("the differential results table");
    assert!(result.table.rows > 0);
    let csv = fs::read_to_string(Path::new(folder).join(&result.table.file)).unwrap();
    assert!(csv.lines().count() > 1);
    assert!(
        csv.contains("ENSG"),
        "the Ensembl IDs were not in the results"
    );
}

#[tokio::test]
async fn authors_counts_go_through_quality_and_changed_genes() {
    let place = TestPlace::new();
    let Some(r) = r_kernel(&place.home).await else {
        return;
    };
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let (_daemon, client) = place.start(Some(&mock), Some(&r.libraries)).await;
    let folder = create_whole(&client, &place, "Authors in R", "authors-r").await;
    check_author_r_steps(&client, &folder, &r).await;
}

#[tokio::test]
async fn live_geo_authors_counts() {
    if std::env::var("SANDHILL_GEO_LIVE").as_deref() != Ok("1") {
        eprintln!(
            "skipping live GEO authors' counts: set SANDHILL_GEO_LIVE=1 to download from NCBI"
        );
        return;
    }
    let place = TestPlace::new();
    let r = r_kernel(&place.home).await;
    let (_daemon, client) = place
        .start(None, r.as_ref().map(|r| r.libraries.as_os_str()))
        .await;
    let study = lookup(&client, WHOLE_STUDY).await;
    assert_eq!(study.accession, WHOLE_STUDY);
    let file = author_file(&study, WHOLE_FILE);
    assert!(
        file.url.starts_with("https://ftp.ncbi.nlm.nih.gov/"),
        "{}",
        file.url
    );
    assert!(file.url.ends_with(WHOLE_PATH), "{}", file.url);
    assert_eq!(file.gsm, None);
    assert!(
        file.bytes.is_none_or(|bytes| bytes > 500_000),
        "{:?}",
        file.bytes
    );
    assert_eq!(study.author_samples.len(), 18);

    let (preview, matches) = read_whole(&client, &study, "live-authors").await;
    assert_eq!(preview.name, WHOLE_FILE);
    assert_eq!(preview.genes, 17_301);
    assert_eq!(preview.columns.len(), 18);
    assert_eq!(preview.verdict, GeoAuthorVerdict::Raw);
    let folder: String = client
        .call(place.create_authors(AuthorCreate {
            accession: WHOLE_STUDY,
            name: "Live authors",
            group: Some("treatment"),
            task: "live-authors-create",
            preview: "live-authors",
            matches: matches.clone(),
        }))
        .await
        .unwrap();
    let analysis = record(&client, &folder).await;
    let item = input(&analysis, GuidedInputRole::AuthorCounts);
    let downloaded = item.downloaded.as_ref().unwrap();
    assert_date(&downloaded.date);
    assert_eq!(downloaded.sha256.len(), 64);
    let authors = downloaded.authors.as_ref().unwrap();
    assert_eq!(authors.files[0].name, WHOLE_FILE);
    assert_eq!(authors.files[0].sha256, downloaded.sha256);
    assert_recorded(authors, &preview, &matches);
    let counts = Counts::read(Path::new(&folder).join(&item.file));
    assert_eq!(counts.rows.len(), preview.genes);
    assert_eq!(counts.samples().len(), preview.columns.len());
    assert!(counts.rows.iter().any(|row| row[0] == "ENSG00000000003"));
    if let Some(r) = r {
        check_author_r_steps(&client, &folder, &r).await;
    }
}

#[tokio::test]
async fn geo_tenx_discovers_filtered_samples_and_whole_study_files() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let study = lookup(&client, SC_ACCESSION).await;
    assert_eq!(study.kind, GeoKind::SingleCell);
    assert_eq!(study.availability, GeoAvailability::NoCounts);
    assert!(study.author_files.is_empty());
    assert!(study.whole_study_files.is_empty());
    let [from_folder, from_manifest, h5, large_header] = study.tenx.as_slice() else {
        panic!("unexpected 10x files: {:?}", study.tenx);
    };
    assert_eq!(from_folder.gsm, SC_KEPT[0]);
    assert_eq!(from_folder.bytes, Some(115));
    assert_eq!(
        from_folder
            .files
            .iter()
            .map(|file| file.name.as_str())
            .collect::<Vec<_>>(),
        [
            "GSM9998801_A_barcodes.tsv",
            "GSM9998801_A_genes.tsv",
            "GSM9998801_A_matrix.mtx"
        ]
    );
    assert_eq!(from_manifest.gsm, SC_KEPT[1]);
    assert_eq!(from_manifest.bytes, Some(230));
    assert!(from_manifest.files.iter().all(|file| {
        file.url.starts_with(&mock.origin)
            && file
                .url
                .contains("/geo/samples/GSM9998nnn/GSM9998802/suppl/")
            && file.gsm.as_deref() == Some(SC_KEPT[1])
    }));
    assert_eq!(h5.gsm, "GSM9998803");
    assert_eq!(h5.files.len(), 1);
    assert_eq!(
        h5.files[0].name,
        "GSM9998803_B_filtered_feature_bc_matrix.h5"
    );
    assert_eq!(large_header.gsm, "GSM9998806");
    assert_eq!(
        study
            .tenx_skipped
            .iter()
            .map(|s| (s.gsm.as_str(), s.reason.as_str()))
            .collect::<Vec<_>>(),
        [
            ("GSM9998804", "Only a raw matrix, with empty droplets."),
            (
                "GSM9998805",
                "Several 10x file sets; Sandhill can't tell which to use."
            ),
            ("GSM9998807", "No 10x files."),
        ],
    );
    assert_eq!(mock.data.requested(SC_MANIFEST), 1);
    assert_eq!(mock.data.requested(SC_ARCHIVE), 0);
    assert_eq!(mock.data.requested(SC_FIRST_FILE), 0);

    let whole = lookup(&client, "GSE999881").await;
    assert_eq!(whole.kind, GeoKind::SingleCell);
    assert!(whole.tenx.is_empty());
    assert_eq!(
        whole
            .whole_study_files
            .iter()
            .map(|f| (f.name.as_str(), f.bytes))
            .collect::<Vec<_>>(),
        [
            ("GSE999881_cells.h5ad", Some(11 * 1024 * 1024)),
            ("matrix.tsv.gz", Some(14 * 1024 * 1024)),
            ("pbmc.RData", Some(19 * 1024 * 1024)),
        ]
    );

    let automatic = lookup(&client, "GSE999882").await;
    assert_eq!(automatic.kind, GeoKind::SingleCell);
    assert!(matches!(
        automatic.availability,
        GeoAvailability::Ready { .. }
    ));
    assert_eq!(gsms(&automatic.samples), ["GSM9998821"]);
    assert_eq!(
        gsms(&automatic.author_samples),
        ["GSM9998821", "GSM9998822"]
    );
    assert_eq!(automatic.tenx.len(), 2);
    assert_eq!(lookup(&client, ACCESSION).await.kind, GeoKind::Bulk);
}

#[tokio::test]
async fn geo_tenx_creates_two_samples_with_original_file_provenance() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let project: String = client
        .call(place.create_tenx(SC_ACCESSION, &SC_KEPT, None, "Single cell GEO"))
        .await
        .unwrap();
    let analysis = record(&client, &project).await;
    assert_eq!(analysis.kind, GuidedKind::SingleCell);
    assert!(
        analysis
            .steps
            .iter()
            .map(|step| step.id)
            .eq(GuidedKind::SingleCell.steps().iter().copied())
    );
    let project_path = Path::new(&project);
    let matrices: Vec<_> = analysis
        .inputs
        .iter()
        .filter(|input| input.sample.is_some())
        .collect();
    assert_eq!(matrices.len(), 2);
    for (&sample, matrix) in ["Donor...A", "donor...A.2"].iter().zip(matrices) {
        assert_eq!(matrix.sample.as_deref(), Some(sample));
        assert_eq!(
            matrix.file,
            format!("data/{sample}/filtered_feature_bc_matrix")
        );
        let folder = project_path.join(&matrix.file);
        assert!(!folder.is_symlink());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3);
        let mut hash = Sha256::new();
        for basename in ["barcodes.tsv.gz", "features.tsv.gz", "matrix.mtx.gz"] {
            let path = folder.join(basename);
            assert!(!path.is_symlink());
            let bytes = fs::read(path).unwrap();
            let file = analysis
                .inputs
                .iter()
                .find(|i| i.file == format!("{}/{basename}", matrix.file))
                .unwrap();
            let download = file.downloaded.as_ref().unwrap();
            let source = mock
                .data
                .served(file.source.strip_prefix(&mock.origin).unwrap());
            assert_eq!(download.accession, SC_ACCESSION);
            assert_date(&download.date);
            assert_eq!(download.sha256, sha256(&source.body));
            assert_eq!(file.sha256, sha256(&bytes));
            if source.path.ends_with(".gz") {
                assert_eq!(bytes, source.body);
            }
            hash.update(basename.as_bytes());
            hash.update(&bytes);
        }
        assert_eq!(matrix.sha256, sandhill_proto::hex(&hash.finalize()));
    }
    assert_eq!(
        read_gzip(project_path.join("data/Donor...A/filtered_feature_bc_matrix/features.tsv.gz")),
        fixture!("GSE999880.genes.tsv")
    );
    assert_eq!(
        read_gzip(project_path.join("data/donor...A.2/filtered_feature_bc_matrix/features.tsv.gz")),
        fixture!("GSE999880.features.tsv")
    );
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(card.organism, Some(Known::told("human".to_owned())));
    let report = write_report(&client, project_path).await;
    assert!(
        report.contains("Filtered 10x files were downloaded from NCBI GEO (GSE999880)"),
        "{report}"
    );
    assert!(report.contains(r"GSM9998802\_B\_5DGE\_matrix.mtx.gz"));
    assert_eq!(mock.data.requested(SC_ARCHIVE), 0);

    let mut create = place.create_tenx(
        SC_ACCESSION,
        &[SC_KEPT[0], SC_KEPT[1], "GSM9998803"],
        Some(SC_GROUP),
        "Filtered H5",
    );
    if let Call::GuidedCreateGeo { language, .. } = &mut create {
        *language = GuidedLanguage::Python;
    }
    let project: String = client.call(create).await.unwrap();
    let analysis = record(&client, &project).await;
    assert_eq!(analysis.language, GuidedLanguage::Python);
    assert_eq!(
        analysis.steps[2].id,
        sandhill_proto::GuidedStepId::Normalise
    );
    let matrix = analysis
        .inputs
        .iter()
        .find(|i| i.sample.as_deref() == Some("Donor.B"))
        .unwrap();
    assert_eq!(matrix.file, "data/Donor.B/filtered_feature_bc_matrix.h5");
    let source = mock
        .data
        .served(matrix.source.strip_prefix(&mock.origin).unwrap());
    assert!(
        source
            .path
            .ends_with("GSM9998803_B_filtered_feature_bc_matrix.h5")
    );
    assert_eq!(
        fs::read(Path::new(&project).join(&matrix.file)).unwrap(),
        source.body
    );
    assert_eq!(
        matrix.downloaded.as_ref().unwrap().sha256,
        sha256(&source.body)
    );
    let card: QuickCard = client
        .call(Call::QuickCard {
            project: project.clone(),
        })
        .await
        .unwrap();
    let factors = &card.factors.as_ref().unwrap().value;
    assert_eq!(factors.len(), 1);
    assert_eq!(factors[0].name, SC_GROUP);
    assert_eq!(factors[0].levels, ["Healthy", "Ill"]);
    assert_eq!(
        factors[0].assignments,
        [
            ("Donor...A".into(), "Healthy".into()),
            ("donor...A.2".into(), "Ill".into()),
            ("Donor.B".into(), "Healthy".into()),
        ]
    );

    let sibling: String = client
        .call(Call::GuidedStartAgain {
            project: project.clone(),
            language: GuidedLanguage::R,
        })
        .await
        .unwrap();
    let restarted = record(&client, &sibling).await;
    assert_eq!(restarted.language, GuidedLanguage::R);
    assert_eq!(restarted.inputs, analysis.inputs);
    let copy = Path::new(&sibling).join(&matrix.file);
    assert!(!copy.is_symlink());
    assert_eq!(fs::read(copy).unwrap(), source.body);
    let sibling_card: QuickCard = client
        .call(Call::QuickCard { project: sibling })
        .await
        .unwrap();
    assert_eq!(sibling_card.factors, card.factors);
}

#[tokio::test]
async fn geo_tenx_checks_disk_space_before_download() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let mut place = TestPlace::new();
    // Each file fits on its own, but their combined 345 bytes cross the reserve.
    place.geo_free_bytes = 20 * GB + 344;
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "Not enough space";
    let result = client
        .call::<String>(place.create_tenx(SC_ACCESSION, &SC_KEPT, None, task))
        .await;
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if
        message.contains("needs 345 bytes") && message.contains("Available space: 20.00 GB")
            && message.contains("less than 20 GB free")),
        "{result:?}"
    );
    assert_eq!(mock.data.requested(SC_FIRST_FILE), 0);
    assert_idle_and_clean(&client, &place, task).await;
}

#[tokio::test]
async fn geo_tenx_accepts_the_exact_reserve_and_refuses_one_byte_less() {
    const H5: &str =
        "/geo/samples/GSM9998nnn/GSM9998803/suppl/GSM9998803_B_filtered_feature_bc_matrix.h5";
    for (total, reserve, reason) in [
        (100 * GB, 10 * GB, "less than 10% of the disk free"),
        (400 * GB, 20 * GB, "less than 20 GB free"),
    ] {
        let mock = MockGeo::start(AnnotationTransfer::Complete).await;
        // The H5 is saved as received, so its published and final sizes agree.
        let download = mock.data.served(H5).body.len() as u64;
        for short_by in [1, 0] {
            let mut place = TestPlace::new();
            place.geo_disk_bytes = total;
            place.geo_free_bytes = reserve + download - short_by;
            let (_daemon, client) = place.start(Some(&mock), None).await;
            let task = "Check space";
            let result = client
                .call::<String>(place.create_tenx(SC_ACCESSION, &["GSM9998803"], None, task))
                .await;
            if short_by == 1 {
                assert!(
                    matches!(&result, Err(ClientError::Remote(message)) if message.contains(reason)),
                    "{result:?}"
                );
                assert_eq!(mock.data.requested(H5), 0);
                assert_idle_and_clean(&client, &place, task).await;
            } else {
                let project = PathBuf::from(result.unwrap());
                let saved = project.join("data/Donor.B/filtered_feature_bc_matrix.h5");
                assert_eq!(fs::metadata(saved).unwrap().len(), download);
            }
        }
    }
}

#[tokio::test]
async fn geo_tenx_refuses_a_raw_matrix_by_barcode_count_and_cleans_up() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "Not a filtered matrix";
    let result = client
        .call::<String>(place.create_tenx(SC_ACCESSION, &["GSM9998806"], None, task))
        .await;
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if
        message.contains("Too many droplets") && message.contains("raw matrix, with empty droplets")),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;
}

#[tokio::test]
async fn geo_tenx_reports_file_progress_and_cancels_cleanly() {
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    *mock.data.hold.lock().unwrap() = Some(SC_FIRST_FILE.into());
    let place = TestPlace::new();
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let task = "Cancel 10x";
    let stop = async {
        loop {
            let progress: Option<GeoProgress> = client
                .call(Call::GeoProgress { task: task.into() })
                .await
                .unwrap();
            if let Some(progress) = progress
                && progress.stage == GeoStage::Files
                && progress.done > 0
            {
                assert_eq!(progress.file, Some([1, 6]));
                assert_eq!(
                    progress.total,
                    Some(mock.data.served(SC_FIRST_FILE).body.len() as u64)
                );
                assert!(cancel_geo(&client, task).await);
                mock.data.author_release.notify_one();
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    };
    let (result, ()) = timeout(Duration::from_secs(15), async {
        tokio::join!(
            client.call::<String>(place.create_tenx(SC_ACCESSION, &SC_KEPT, None, task)),
            stop
        )
    })
    .await
    .expect("did not see a partial 10x download");
    assert!(
        matches!(&result, Err(ClientError::Remote(message)) if message.starts_with(CANCELLED_ERROR)),
        "{result:?}"
    );
    assert_idle_and_clean(&client, &place, task).await;
}

#[tokio::test]
async fn geo_tenx_r_sets_aside_non_gene_expression_rows() {
    let mut place = TestPlace::new();
    // The runner previously refused this 345-byte download with 31 GB free.
    place.geo_free_bytes = 31 * GB;
    let rscript = std::env::var_os("SANDHILL_TEST_RSCRIPT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let brew = PathBuf::from("/opt/homebrew/bin/Rscript");
            if brew.is_file() {
                brew
            } else {
                PathBuf::from("Rscript")
            }
        });
    let mock = MockGeo::start(AnnotationTransfer::Complete).await;
    let (_daemon, client) = place.start(Some(&mock), None).await;
    let project: String = client
        .call(place.create_tenx(SC_ACCESSION, &SC_KEPT, None, "CITE-seq"))
        .await
        .unwrap();
    let output = match home_command(rscript, &place.home)
        .args([
            "--vanilla",
            "-e",
            r#"
            if (!requireNamespace("Matrix", quietly = TRUE)) quit(status = 77L)
            args <- commandArgs(trailingOnly = TRUE)
            source(args[[1L]])
            reader <- environment(sandhill_quick)$sc_input
            v2 <- reader(list(name = "v2", path = args[[2L]]))
            stopifnot(identical(dim(v2$counts), c(2L, 2L)),
                      v2$antibody_rows_set_aside == 0)
            cite <- reader(list(name = "CITE", path = args[[3L]]))
            stopifnot(identical(dim(cite$counts), c(2L, 2L)),
                      identical(cite$genes$gene_id, c("g1", "g2")),
                      identical(rownames(v2$counts), rownames(cite$counts)),
                      sum(cite$counts) == 79, cite$antibody_rows_set_aside == 1,
                      cite$other_feature_rows_set_aside == 1)
            if (requireNamespace("Seurat", quietly = TRUE) &&
                utils::packageVersion("Seurat") >= "5.0.0") {
              result <- sandhill_quick(list(action = "sc_read",
                samples = list(list(name = "CITE", path = args[[3L]]))))
              stopifnot(grepl("Antibody rows set aside: 1", result$sentence, fixed = TRUE),
                        result$facts$samples[[1L]]$antibody_rows_set_aside == 1)
            }
        "#,
        ])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/quick/quick.R"))
        .arg(Path::new(&project).join("data/Donor...A/filtered_feature_bc_matrix"))
        .arg(Path::new(&project).join("data/donor...A.2/filtered_feature_bc_matrix"))
        .output()
        .await
    {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            eprintln!("Skipping the 10x reader check: Rscript is not installed.");
            return;
        }
        result => result.unwrap(),
    };
    if output.status.code() == Some(77) {
        eprintln!("Skipping the 10x reader check: R's Matrix package is not installed.");
        return;
    }
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
async fn live_geo_single_cell() {
    if std::env::var("SANDHILL_GEO_LIVE").as_deref() != Ok("1") {
        eprintln!("Skipping live 10x GEO: set SANDHILL_GEO_LIVE=1 to download from NCBI.");
        return;
    }
    const PBMC: &str = "GSE166992";
    let accession = std::env::var("SANDHILL_GEO_SC_LIVE").unwrap_or_else(|_| PBMC.into());
    let place = TestPlace::new();
    let (_daemon, client) = place.start(None, None).await;
    let study = lookup(&client, &accession).await;
    assert_eq!(study.kind, GeoKind::SingleCell);
    let mut usable: Vec<_> = study.tenx.iter().collect();
    usable.sort_by_key(|s| s.bytes.unwrap_or(u64::MAX));
    let (samples, group) = if accession == PBMC {
        assert_eq!(usable.len(), 8);
        assert!(
            study
                .tenx_skipped
                .iter()
                .any(|s| s.gsm == "GSM5090452" && s.reason == "No 10x files.")
        );
        let mut groups = [Vec::new(), Vec::new()];
        let metadata = if study.author_samples.is_empty() {
            &study.samples
        } else {
            &study.author_samples
        };
        for tenx in usable {
            let sample = metadata.iter().find(|s| s.gsm == tenx.gsm).unwrap();
            let disease = sample.group_value(SC_GROUP).unwrap();
            let chosen = &mut groups[usize::from(disease != "Healthy")];
            if chosen.len() < 2 {
                chosen.push(tenx.gsm.as_str());
            }
        }
        assert!(groups.iter().all(|group| group.len() == 2));
        (groups.concat(), Some(SC_GROUP))
    } else {
        assert!(!usable.is_empty());
        (
            usable.into_iter().take(2).map(|s| s.gsm.as_str()).collect(),
            None,
        )
    };
    let project: String = client
        .call(place.create_tenx(&accession, &samples, group, "Live 10x GEO"))
        .await
        .unwrap();
    let analysis = record(&client, &project).await;
    assert_eq!(analysis.kind, GuidedKind::SingleCell);
    assert_eq!(
        analysis
            .inputs
            .iter()
            .filter(|i| i.sample.is_some())
            .count(),
        samples.len()
    );
    assert!(
        analysis
            .inputs
            .iter()
            .filter(|i| i.downloaded.is_some())
            .all(|i| i
                .source
                .starts_with("https://ftp.ncbi.nlm.nih.gov/geo/samples/"))
    );
    if accession == PBMC {
        let card: QuickCard = client.call(Call::QuickCard { project }).await.unwrap();
        let factor = &card.factors.as_ref().unwrap().value[0];
        assert_eq!(factor.name, SC_GROUP);
        assert_eq!(factor.levels.first().map(String::as_str), Some("Healthy"));
    }
}
