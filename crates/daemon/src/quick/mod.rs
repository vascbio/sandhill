//! Explore a Table (named Quick Tools in the code): session folders, the
//! What we know card, the R packages it needs, and its fixed R templates.
//! See `docs/design/quick-tools-plan.md`.

pub(crate) mod answer;
pub mod approved;
pub(crate) mod archive;
pub mod asked;
mod bench_samples;
pub(crate) mod blots;
pub mod card;
mod cell_ranger;
pub mod compare_script;
pub mod design;
pub mod differential_design;
mod download;
pub(crate) mod env_actions;
mod env_check;
pub(crate) mod env_updates;
pub(crate) mod environments;
pub mod figure_choices;
pub(crate) mod figure_options;
pub mod folder;
pub(crate) mod geo;
pub mod guide_ai;
pub(crate) mod guide_r_packages;
pub(crate) mod guide_work;
pub(crate) mod guide_workbook;
pub mod guided;
mod guided_openmp;
pub(crate) mod guided_python;
mod guided_sccoda;
pub(crate) mod images;
pub mod install;
pub mod install_failure;
pub(crate) mod interrupted;
pub(crate) mod mixed;
pub(crate) mod not_begun;
pub(crate) mod number;
pub(crate) mod own;
mod own_copy;
pub(crate) mod own_lock;
mod package_inventory;
pub(crate) mod package_names;
mod package_plan;
pub(crate) mod package_search;
pub(crate) mod package_target;
pub mod paste;
pub(crate) mod pathway_libraries;
pub(crate) mod project_packages;
pub mod python;
pub(crate) mod python_report;
pub(crate) mod python_run;
pub(crate) mod qpcr;
pub mod read_quality_figures;
mod readings;
pub mod reads;
pub mod recognise;
pub mod record;
mod renviron;
pub(crate) mod report_bulk;
pub mod run;
mod runtime_plan;
pub(crate) mod scsa;
pub mod session_file;
pub mod setup;
pub(crate) mod sources;
mod space;
pub(crate) mod staged;
pub mod step_choices;
pub mod step_figures;
pub mod step_kept;
pub mod step_result;
pub mod step_run;
pub mod step_undrawn;
mod undo;
mod upgrades;

/// The proxy Sandhill's downloads go through; the app's own downloads
/// (servers' files) use it too.
pub use sources::proxy;

fn hash_file(hash: &mut impl sha2::Digest, path: &std::path::Path) -> std::io::Result<()> {
    hash_reader(hash, std::fs::File::open(path)?)
}

fn hash_reader(hash: &mut impl sha2::Digest, mut file: impl std::io::Read) -> std::io::Result<()> {
    let mut buffer = [0; 128 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            return Ok(());
        }
        hash.update(&buffer[..n]);
    }
}

#[cfg(test)]
#[path = "../../tests/common/processes.rs"]
pub(crate) mod test_common;
