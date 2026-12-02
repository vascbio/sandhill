//! The phase 1 Guide, a real isolated reader, and the signed tile response.
mod common;

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::*;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::time::{sleep, timeout};

async fn daemon(root: &Path, with_python: bool) -> (Client, Child) {
    let home = root.join("home");
    fs::create_dir(&home).unwrap();
    let state = root.join("state");
    let mut command = Command::new(env!("CARGO_BIN_EXE_sandhilld"));
    command
        .args(["--state-dir", state.to_str().unwrap(), "serve"])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .env("SHELL", "/bin/bash")
        .envs(common::daemon_env(root, false))
        .stdin(Stdio::null())
        .stderr(fs::File::create(root.join("daemon.log")).unwrap())
        .kill_on_drop(true);
    if !with_python {
        command.env_remove("SANDHILL_TEST_PYTHON");
    }
    let child = command.spawn().unwrap();
    let client = timeout(Duration::from_secs(10), async {
        loop {
            if let Ok(client) = Client::connect_unix(&state.join("sandhilld.sock")).await {
                break client;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    (client, child)
}

async fn finished(client: &Client, job: QuickInstalling) {
    timeout(Duration::from_secs(90), async {
        loop {
            let terminals: Vec<TerminalInfo> = client.call(Call::ListTerminals).await.unwrap();
            if let Some(t) = terminals
                .into_iter()
                .find(|t| t.id == job.job.id && !t.running)
            {
                assert_eq!(
                    t.exit.and_then(|e| e.code),
                    Some(0),
                    "{}",
                    fs::read_to_string(&job.log).unwrap_or_default()
                );
                break;
            }
            sleep(Duration::from_millis(75)).await;
        }
    })
    .await
    .unwrap_or_else(|_| {
        panic!(
            "Image job timed out: {}",
            fs::read_to_string(job.log).unwrap_or_default()
        )
    });
}

async fn read(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.into(),
        })
        .await
        .unwrap()
}

async fn tile_values(tile: ImageTile) -> Vec<f64> {
    assert_eq!(tile.encoding, "f64le");
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", tile.url.port))
        .await
        .unwrap();
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        tile.url.path
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await.unwrap();
    assert!(
        bytes.starts_with(b"HTTP/1.1 200"),
        "{:?}",
        &bytes[..bytes.len().min(150)]
    );
    let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(bytes.len() - split, (tile.width * tile.height * 8) as usize);
    bytes[split..]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bits| f64::from_le_bytes(*bits))
        .collect()
}

#[tokio::test]
async fn imaging_review_and_missing_outside_reader() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let result: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    if result.tools.plan.state != ReadsToolsState::Unsupported {
        assert_eq!(result.tools.plan.state, ReadsToolsState::NotInstalled);
        assert!(result.measurement.as_ref().unwrap().installed_bytes > 0);
        for tool in [
            "tifffile",
            "czifile",
            "liffile",
            "oirfile",
            "nd2",
            "imagecodecs",
        ] {
            assert_eq!(
                result.licences.get(tool).map(String::as_str),
                Some("BSD-3-Clause")
            );
        }
        assert!(
            result
                .tools
                .pinned_packages
                .iter()
                .all(|p| p.source == "conda-forge")
        );
        assert!(
            result
                .tools
                .pinned_packages
                .iter()
                .all(|p| !p.name.contains("torch"))
        );
    }
    let wrong = client
        .call::<Value>(Call::RunImagingTools {
            review: "guessed".into(),
        })
        .await
        .unwrap_err();
    assert!(wrong.to_string().contains("Review sandhill-imaging"));
    let path = root.join("data.czi");
    fs::write(&path, "").unwrap();
    let opened: ImageOpen = client
        .call(Call::OpenImage {
            source: ImageSource::File {
                path: path.to_string_lossy().into(),
                series: 0,
            },
        })
        .await
        .unwrap();
    assert_eq!(opened, ImageOpen::NeedsImaging);
    assert!(!root.join("home/.sandhill").is_dir());
}

#[tokio::test]
async fn linked_images_channels_samples_quality_and_pixels() {
    let Some(python) = common::python() else {
        return;
    };
    let modules = common::python_command(&python)
        .args([
            "-c",
            "import numpy, scipy, tifffile, imagecodecs, zarr; from PIL import Image",
        ])
        .output()
        .unwrap();
    if !modules.status.success() {
        eprintln!(
            "skipping imaging: install the TIFF readers in the isolated test environment ({})",
            String::from_utf8_lossy(&modules.stderr)
        );
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("originals");
    fs::create_dir(&originals).unwrap();
    let synthetic = r#"
from pathlib import Path
import sys
import numpy as np
import tifffile
from PIL import Image
from scipy.ndimage import gaussian_filter
out = Path(sys.argv[1])
rng = np.random.default_rng(111)
base = rng.integers(80, 180, size=(32, 40), dtype=np.uint16)
for sample, slices in [('P01_N', 4), ('P02_T', 2), ('P03_T', 4), ('NoPrimary_T', 2)]:
    pixels = np.stack([np.stack([base + 100*z, base + 50*z, base + 30*z])
                       for z in range(slices)]).astype(np.uint16)
    if sample == 'P01_N':
        pixels[:,1,4:13,4:13] = 4095
    if sample == 'P02_T':
        pixels[:,1:3,7:13,5:12] = 3000
    if sample == 'P03_T':
        pixels[:,0] = gaussian_filter(pixels[:,0], sigma=(0,3,3))
        pixels[:,1:3] += 500
        pixels[:,1:3,:8,:9] //= 3
    metadata = {'axes':'ZCYX','PhysicalSizeX':0.4,'PhysicalSizeY':0.5,
                'PhysicalSizeZ':4.0,'SignificantBits':12,
                'Channel':{'Name':['DAPI','Green','Red'],
                           'EmissionWavelength':[460.0, 540.0, 670.0]},
                'Plane':{'ExposureTime':[100 if sample.endswith('_N') else 200]*(slices*3),
                         'ExposureTimeUnit':['ms']*(slices*3)}}
    tifffile.imwrite(out / (sample+'_field01.ome.tif'), pixels, metadata=metadata)
Image.fromarray(np.zeros((32,40,3),dtype=np.uint8)).save(out/'P01_N_field01_merged.jpg')
Image.fromarray(np.zeros((32,40,3),dtype=np.uint8)).save(out/'P07_T_field01.jpg')
tifffile.imwrite(out/'plain_rgb.tiff', np.zeros((32,40,3),dtype=np.uint8), photometric='rgb')
for c in range(3):
    tifffile.imwrite(out / ('P04_N_field01_ch0'+str(c)+'.tif'),base+40*c)
(out/'bad.oir').write_bytes(b'not an OIR')
(out/'unsupported.ims').write_bytes(b'not a reader')
"#;
    let generate = common::python_command(&python)
        .args(["-c", synthetic])
        .arg(&originals)
        .output()
        .unwrap();
    assert!(
        generate.status.success(),
        "{}",
        String::from_utf8_lossy(&generate.stderr)
    );
    let (client, _daemon) = daemon(&root, true).await;
    let found: Vec<ImageCandidate> = client
        .call(Call::FindImages {
            folder: originals.to_string_lossy().into(),
        })
        .await
        .unwrap();
    assert_eq!(found.len(), 12);
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "Images from the microscope".into(),
            folder: originals.to_string_lossy().into(),
            sheet: None,
        })
        .await
        .unwrap();
    let guide = read(&client, &project).await;
    assert_eq!(guide.kind, GuidedKind::Immunofluorescence);
    assert_eq!(
        guide.steps.iter().map(|s| s.id.label()).collect::<Vec<_>>(),
        [
            "Your images",
            "Channels",
            "Your samples",
            "Image quality",
            "Find the cells",
            "Check the cells",
            "Positive cells",
            "Positive areas",
            "Compare groups",
            "Report"
        ]
    );
    assert!(guide.inputs.iter().all(|file| file.sha256.is_empty() && Path::new(&project).join(&file.file).is_symlink()));
    let started = client
        .call(Call::ReadImages {
            project: project.clone(),
            allow_scheduler_node: false,
            channel_endings: None,
        })
        .await
        .unwrap();
    finished(&client, started).await;
    let guide = read(&client, &project).await;
    assert!(guide.inputs.iter().all(|file| file.sha256.len() == 64));
    let state = guide.imaging.unwrap();
    assert!(
        state
            .aside
            .iter()
            .any(|image| image.file.ends_with("merged.jpg") && image.export.is_none()),
        "{:?}",
        state.aside
    );
    for extension in ["ims", "oir"] {
        assert!(state.aside.iter().any(|line| {
            line.file.ends_with(extension)
                && line
                    .export
                    .as_ref()
                    .is_some_and(|how| how.contains("OME-TIFF"))
        }));
    }
    let control = state
        .fields
        .iter()
        .find(|f| f.role == ImageRole::NoPrimary)
        .unwrap();
    assert!(control.name.contains("NoPrimary"));
    let field = state.fields.iter().find(|f| f.sample == "P01_N").unwrap();
    assert_eq!(field.channels[0].bit_depth, Some(12));
    assert_eq!(field.channels[0].settings["exposure"], "100 ms");
    assert_eq!(field.thickness_um(), Some(12.0));
    assert!(
        field
            .warnings
            .iter()
            .any(|warning| warning.contains("Thicker"))
    );
    assert!(
        state
            .fields
            .iter()
            .any(|f| f.display_only && f.sample == "P07_T")
    );
    let joined = state.fields.iter().find(|f| f.sample == "P04_N").unwrap();
    assert_eq!(
        joined
            .planes
            .iter()
            .map(|p| p.file.as_str())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        3
    );
    let joined_id = joined.id.clone();
    let image = ImageSource::Analysis {
        project: project.clone(),
        field: field.id.clone(),
    };
    let field_id = field.id.clone();

    let state: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: state.revision,
            assignments: Vec::new(),
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::NotRecorded,
            manual_pixel_um: Some([0.4, 0.5]),
            without_brightness: None,
        })
        .await
        .unwrap();
    let mut markers: Vec<_> = ["Nuclei", "CD31", "αSMA"]
        .into_iter()
        .enumerate()
        .map(|(i, marker)| ImageMarker {
            marker: marker.into(),
            use_as: if i == 0 {
                ImageChannelUse::Nuclei
            } else {
                ImageChannelUse::Marker
            },
            colour: None,
            source_channels: std::collections::BTreeMap::from([(joined_id.clone(), i as u32)]),
        })
        .collect();
    markers[0].colour = Some("#596bff".into());
    let state: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: state.revision,
            markers,
        })
        .await
        .unwrap();
    let sheet = root.join("samples.csv");
    fs::write(&sheet, "Sample,Describe\nP01_N,\"Normal, here\"\n").unwrap();
    let rows: Vec<ImageSample> = client
        .call(Call::ReadImageSampleSheet {
            path: sheet.to_string_lossy().into(),
            worksheet: None,
        })
        .await
        .unwrap();
    assert_eq!(rows[0].factors["Describe"], "Normal, here");
    let mut samples = state.samples.clone();
    samples.unit = Some(ImageSampleUnit::Person);
    samples.group_factor = Some("group".into());
    let state: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: state.revision,
            samples,
        })
        .await
        .unwrap();
    assert!(state.samples.rows.iter().all(|row| row.fields == 1));
    let table = state.table.as_ref().unwrap();
    assert!(Path::new(&project).join(&table.file).is_file() && table.sha256.len() == 64);

    // How the fields were chosen feeds only the methods: Channels and Your
    // samples keep their states.
    let before = read(&client, &project).await;
    let settings = before.imaging.as_ref().unwrap().settings.clone();
    let state: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: state.revision,
            assignments: Vec::new(),
            projection: settings.projection,
            field_choice: FieldChoice::ByStaining,
            manual_pixel_um: settings.manual_pixel_um,
            without_brightness: None,
        })
        .await
        .unwrap();
    assert_eq!(state.settings.field_choice, FieldChoice::ByStaining);
    let after = read(&client, &project).await;
    assert_eq!(before.steps[1].status, GuidedStatus::Done);
    assert_eq!(after.steps[1].status, before.steps[1].status);
    assert_eq!(after.steps[2].status, before.steps[2].status);

    let opened: ImageOpen = client
        .call(Call::OpenImage {
            source: image.clone(),
        })
        .await
        .unwrap();
    let ImageOpen::Ready {
        fields,
        ranges,
        group,
        ..
    } = opened
    else {
        panic!("{opened:?}")
    };
    assert_eq!(group.as_deref(), Some("N"));
    assert_eq!(ranges, state.ranges);
    let field = &fields[0];
    assert_eq!(field.channels[1].name.as_deref(), Some("CD31"));
    let sum_count = field.sum_count;
    assert_eq!(sum_count, 2);
    let sum_first = field.sum_first;
    let request = |layer| Call::ReadImagePixel {
        source: image.clone(),
        layer,
        x: 5,
        y: 5,
    };
    let value: Vec<f64> = client
        .call(request(ImageLayer::Slice { z: 0 }))
        .await
        .unwrap();
    assert_eq!(value[1], 4095.0);
    let sum: Vec<f64> = client.call(request(ImageLayer::Brightness)).await.unwrap();
    assert_eq!(sum[1], 4095.0 * f64::from(sum_count));
    assert!(sum_first + sum_count <= field.slices);
    let tile = client
        .call(Call::ReadImageTile {
            source: image.clone(),
            layer: ImageLayer::Slice { z: 0 },
            channel: 1,
            level: 0,
            x: 0,
            y: 0,
        })
        .await
        .unwrap();
    assert_eq!(tile_values(tile).await[5 * 40 + 5], 4095.0);
    let storage: Value = client
        .call(Call::ImageDisplayStorage {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert!(storage["bytes"].as_u64().unwrap() > 0);
    let deleted: Value = client
        .call(Call::DeleteImageDisplays {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(deleted, storage);
    assert!(originals.join("P01_N_field01.ome.tif").is_file());

    let started = client
        .call(Call::CheckImages {
            project: project.clone(),
            allow_scheduler_node: false,
        })
        .await
        .unwrap();
    finished(&client, started).await;
    let state = read(&client, &project).await.imaging.unwrap();
    let quality = state.quality.as_ref().unwrap();
    assert_eq!(
        quality.fields_checked,
        state.fields.len() as u32,
        "{:?}",
        quality.checks
    );
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.id == "saturation" && c.fields.contains(&field_id))
    );
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.id == "bleed_through" && c.status == ImageCheckStatus::Later)
    );
    assert!(quality.needs_settings_confirmation);
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.id == "uneven_light" && c.status == ImageCheckStatus::Warning)
    );
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.id == "dim" && c.status == ImageCheckStatus::Note)
    );
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.id == "background" && c.status == ImageCheckStatus::Warning)
    );
    assert!(quality.suggest_exclude_autofluorescence);
    assert!(
        quality
            .checks
            .iter()
            .any(|c| c.id == "autofluorescence" && c.findings.iter().any(|f| !f.points.is_empty()))
    );

    assert!(
        quality
            .settings_by_group
            .iter()
            .any(|c| c.setting == "exposure"
                && c.values["N"].contains_key("100 ms")
                && c.values["T"].contains_key("200 ms"))
    );
    let blurred = state
        .fields
        .iter()
        .find(|field| field.sample == "P03_T")
        .unwrap();
    assert!(
        quality.checks.iter().any(|check| check.id == "focus"
            && check
                .findings
                .iter()
                .any(|finding| finding.field == blurred.id && finding.example_field.is_some())),
        "{:?}",
        quality.checks
    );
    let state: GuidedImaging = client
        .call(Call::SaveImageQuality {
            project: project.clone(),
            revision: state.revision,
            settings_confirmed: true,
            exclude_autofluorescence: true,
        })
        .await
        .unwrap();
    assert!(state.settings.exclude_autofluorescence);
    let state: GuidedImaging = client
        .call(Call::SetImageExclusion {
            project: project.clone(),
            revision: state.revision,
            field: field_id.clone(),
            reason: Some("Saturated patch".into()),
        })
        .await
        .unwrap();
    assert!(
        state
            .fields
            .iter()
            .any(|f| f.id == field_id && f.exclusion.as_deref() == Some("Saturated patch"))
    );
    let switched: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: state.revision,
            assignments: Vec::new(),
            projection: ImageProjection::Sharpest,
            field_choice: FieldChoice::ByNuclei,
            manual_pixel_um: Some([0.4, 0.5]),
            without_brightness: None,
        })
        .await
        .unwrap();
    let selected = switched
        .fields
        .iter()
        .find(|field| field.id == field_id)
        .unwrap();
    assert_eq!(
        (selected.sum_first, selected.sum_count),
        (selected.sharpest, 1)
    );
    // The projection changes what is measured: the later steps go out of
    // date.
    assert_eq!(
        read(&client, &project).await.steps[1].status,
        GuidedStatus::OutOfDate
    );
    let sharpest: Vec<f64> = client
        .call(request(ImageLayer::Slice {
            z: selected.sharpest,
        }))
        .await
        .unwrap();
    let displayed: Vec<f64> = client.call(request(ImageLayer::Finding)).await.unwrap();
    assert_eq!(displayed, sharpest);

    let outside = |name: &str| ImageSource::File {
        path: originals.join(name).to_string_lossy().into(),
        series: 0,
    };
    let opened: ImageOpen = client
        .call(Call::OpenImage {
            source: outside("P01_N_field01.ome.tif"),
        })
        .await
        .unwrap();
    let ImageOpen::Ready { fields, ranges, .. } = opened else {
        panic!("{opened:?}")
    };
    assert_eq!(fields[0].ranges, ranges);
    let plain: ImageOpen = client
        .call(Call::OpenImage {
            source: outside("plain_rgb.tiff"),
        })
        .await
        .unwrap();
    assert_eq!(plain, ImageOpen::PlainPicture);
    // Replacing a linked original must invalidate its cached range and tile.
    fs::write(originals.join("P01_N_field01.ome.tif"), b"different image").unwrap();
    let changed = client
        .call::<Value>(Call::OpenImage { source: image })
        .await
        .unwrap_err();
    assert!(changed.to_string().contains("original changed"));
}

#[tokio::test]
async fn imaging_install_records_and_repairs_the_isolated_prefix() {
    if std::env::var_os("SANDHILL_TEST_IMAGING_INSTALL").is_none() {
        eprintln!(
            "skipping sandhill-imaging make/repair: set SANDHILL_TEST_IMAGING_INSTALL to allow package downloads in a temporary folder"
        );
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    if review.tools.plan.state == ReadsToolsState::Unsupported {
        eprintln!("skipping sandhill-imaging make/repair: no pin for this platform");
        return;
    }
    assert!(
        review.tools.problems.is_empty(),
        "{:?}",
        review.tools.problems
    );
    let prefix = std::path::PathBuf::from(&review.tools.plan.folder);
    assert!(prefix.starts_with(root.join("home")));
    let make = client
        .call(Call::RunImagingTools {
            review: review.tools.review.unwrap(),
        })
        .await
        .unwrap();
    finished(&client, make).await;
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(review.tools.plan.state, ReadsToolsState::Ready);
    assert!(review.tools.installed.is_some());
    let python = prefix.join("bin/python");
    fs::rename(&python, prefix.join("bin/python-disabled-for-repair")).unwrap();
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(review.tools.plan.state, ReadsToolsState::NeedsRepair);
    assert!(!review.tools.differences.is_empty());
    let repair = client
        .call(Call::RunImagingTools {
            review: review.tools.review.unwrap(),
        })
        .await
        .unwrap();
    finished(&client, repair).await;
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(review.tools.plan.state, ReadsToolsState::Ready);
    assert!(review.tools.installed.is_some() && python.is_file());
}

#[tokio::test]
async fn the_start_pages_sample_sheet_is_linked_beside_the_images() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("originals");
    fs::create_dir(&originals).unwrap();
    // Found by their names only: nothing is read, so no reader is needed.
    fs::write(originals.join("P01_T_field01.czi"), b"not read yet").unwrap();
    fs::write(originals.join("P01_N_field01.czi"), b"not read yet").unwrap();
    let sheet = root.join("samples.csv");
    fs::write(&sheet, "Sample,tissue\nP01_T,Tumour\nP01_N,Normal\n").unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "With a sheet".into(),
            folder: originals.to_string_lossy().into(),
            sheet: Some(sheet.to_string_lossy().into()),
        })
        .await
        .unwrap();
    let guide = read(&client, &project).await;
    let linked = guide
        .inputs
        .iter()
        .find(|input| input.role == GuidedInputRole::SampleSheet)
        .expect("the sheet is recorded");
    assert_eq!(linked.file, "data/samples.csv");
    assert_eq!(linked.sha256.len(), 64);
    assert!(
        Path::new(&project)
            .join("data/samples.csv")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        guide
            .inputs
            .iter()
            .filter(|input| input.role == GuidedInputRole::MicroscopeImage)
            .count(),
        2
    );
    // The sheet reads as Your samples' rows on the same device.
    let rows: Vec<ImageSample> = client
        .call(Call::ReadImageSampleSheet {
            path: Path::new(&project)
                .join(&linked.file)
                .to_string_lossy()
                .into(),
            worksheet: None,
        })
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[0].factors.get("tissue").map(String::as_str),
        Some("Tumour")
    );
    // A sheet that isn't a table is refused before anything is made.
    let wrong = client
        .call::<String>(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "Wrong sheet".into(),
            folder: originals.to_string_lossy().into(),
            sheet: Some(root.join("missing.csv").to_string_lossy().into()),
        })
        .await;
    assert!(wrong.is_err());
    assert!(!root.join("Wrong sheet").exists());
}

#[tokio::test]
async fn a_size_or_wavelength_of_zero_reads_as_unknown() {
    let Some(python) = common::python() else {
        return;
    };
    let modules = common::python_command(&python)
        .args(["-c", "import numpy, tifffile, imagecodecs, zarr"])
        .output()
        .unwrap();
    if !modules.status.success() {
        eprintln!("skipping imaging: install the TIFF readers in the isolated test environment");
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    // Some archives' files say 0 where the microscope didn't record a size.
    let write = r#"
import sys
import numpy as np
import tifffile
pixels = (np.arange(2 * 24 * 32, dtype=np.uint16).reshape(2, 24, 32) % 4000)
tifffile.imwrite(sys.argv[1], pixels, metadata={
    'axes': 'CYX', 'PhysicalSizeX': 0.0, 'PhysicalSizeY': 0.0,
    'Channel': {'Name': ['DAPI', 'Marker'], 'EmissionWavelength': [0.0, 520.0]}})
"#;
    let path = root.join("zero.ome.tif");
    let made = common::python_command(&python)
        .args(["-c", write])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root, true).await;
    let opened: ImageOpen = client
        .call(Call::OpenImage {
            source: ImageSource::File {
                path: path.to_string_lossy().into(),
                series: 0,
            },
        })
        .await
        .unwrap();
    let ImageOpen::Ready { fields, .. } = opened else {
        panic!("{opened:?}")
    };
    assert_eq!(fields[0].pixel_x_um, None);
    assert_eq!(fields[0].pixel_y_um, None);
    assert_eq!(fields[0].channels[0].emission_nm, None);
    assert_eq!(fields[0].channels[1].emission_nm, Some(520.0));
}

/// The test interpreter has the readers, or the test says why it skips.
fn readers(python: &Path) -> bool {
    let modules = common::python_command(python)
        .args([
            "-c",
            "import numpy, tifffile, imagecodecs, zarr; from PIL import Image",
        ])
        .output()
        .unwrap();
    if !modules.status.success() {
        eprintln!("skipping imaging: install the TIFF readers in the isolated test environment");
    }
    modules.status.success()
}

async fn create_and_read(
    client: &Client,
    root: &Path,
    name: &str,
    folder: &Path,
    endings: Option<Vec<String>>,
) -> (String, GuidedAnalysis) {
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: name.into(),
            folder: folder.to_string_lossy().into(),
            sheet: None,
        })
        .await
        .unwrap();
    let job: QuickInstalling = client
        .call(Call::ReadImages {
            project: project.clone(),
            allow_scheduler_node: false,
            channel_endings: endings,
        })
        .await
        .unwrap();
    finished(client, job).await;
    let analysis = read(client, &project).await;
    (project, analysis)
}

#[tokio::test]
async fn channel_files_join_past_an_imagexpress_id_and_by_the_persons_endings() {
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let express = root.join("imagexpress");
    let named = root.join("named");
    fs::create_dir(&express).unwrap();
    fs::create_dir(&named).unwrap();
    // BBBC006's names: <plate>_<well>_s<site>_w<channel><GUID>.tif, a new
    // GUID for every file; and a lab's own "-DAPI" and "-Actin". BBBC006
    // keeps each focus level in its own archive, so the same names come
    // in two folders, z_15 and z_16, side by side.
    let write = r#"
import sys, uuid
from pathlib import Path
import numpy as np
import tifffile
express, named = Path(sys.argv[1]), Path(sys.argv[2])
rng = np.random.default_rng(6)
names = {(well, site, channel): f'mcf-z-stacks-03212011_{well}_s{site}_w{channel}{uuid.uuid4()}.tif'
         for well in ['a01', 'a02'] for site in [1, 2] for channel in [1, 2]}
for z in ['z_15', 'z_16']:
    (express / z).mkdir()
    for name in names.values():
        pixels = rng.integers(100, 3000, size=(26, 34), dtype=np.uint16)
        tifffile.imwrite(express / z / name, pixels)
for field in ['fieldA', 'fieldB']:
    for stain in ['DAPI', 'Actin']:
        tifffile.imwrite(named / f'{field}-{stain}.tif',
                         rng.integers(100, 3000, size=(26, 34), dtype=np.uint16))
"#;
    let made = common::python_command(&python)
        .args(["-c", write])
        .arg(&express)
        .arg(&named)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root, true).await;

    let (_, analysis) =
        create_and_read(&client, &root, "ImageXpress analysis", &express, None).await;
    let imaging = analysis.imaging.unwrap();
    // Two focus levels of 2 wells × 2 sites: the same names in two folders
    // never join across them.
    assert_eq!(imaging.fields.len(), 8, "{:?}", imaging.aside);
    for field in &imaging.fields {
        assert_eq!(field.channels.len(), 2);
        let files: std::collections::HashSet<&str> =
            field.planes.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(files.len(), 2, "one file per channel");
        let folders: std::collections::HashSet<&str> = files
            .iter()
            .map(|f| f.rsplit_once('/').map_or("", |(dir, _)| dir))
            .collect();
        assert_eq!(folders.len(), 1, "one focus level's folder: {files:?}");
        assert!(field.sample.starts_with("mcf-z-stacks-03212011_a0"));
        assert_eq!(
            field
                .channels
                .iter()
                .map(|c| c.name.clone().unwrap_or_default())
                .collect::<Vec<_>>(),
            ["w1", "w2"]
        );
    }

    // Names the usual endings don't fit stay one field per file, until
    // the person says how they end (Change the Endings…).
    let (project, analysis) = create_and_read(&client, &root, "Named analysis", &named, None).await;
    assert_eq!(analysis.imaging.unwrap().fields.len(), 4);
    let job: QuickInstalling = client
        .call(Call::ReadImages {
            project: project.clone(),
            allow_scheduler_node: false,
            channel_endings: Some(vec!["-DAPI".into(), "-Actin".into()]),
        })
        .await
        .unwrap();
    finished(&client, job).await;
    let imaging = read(&client, &project).await.imaging.unwrap();
    assert_eq!(imaging.settings.channel_endings, ["-DAPI", "-Actin"]);
    assert_eq!(imaging.fields.len(), 2);
    assert!(imaging.fields.iter().all(|f| {
        f.channels
            .iter()
            .map(|c| c.name.clone().unwrap_or_default())
            .collect::<Vec<_>>()
            == ["DAPI", "Actin"]
    }));
    // The same ending twice is refused before anything is read.
    let twice = client
        .call::<QuickInstalling>(Call::ReadImages {
            project,
            allow_scheduler_node: false,
            channel_endings: Some(vec!["-dapi".into(), "-DAPI".into()]),
        })
        .await;
    assert!(twice.is_err());
}

#[tokio::test]
async fn display_copies_alone_go_on_without_brightness() {
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let pictures = root.join("pictures");
    fs::create_dir(&pictures).unwrap();
    let write = r#"
import sys
from pathlib import Path
import numpy as np
from PIL import Image
out = Path(sys.argv[1])
for name in ['P01_T_field01', 'P01_N_field01', 'P02_T_field01', 'P02_N_field01']:
    Image.fromarray(np.full((30, 40, 3), 90, dtype=np.uint8)).save(out / (name + '.png'))
"#;
    let made = common::python_command(&python)
        .args(["-c", write])
        .arg(&pictures)
        .output()
        .unwrap();
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );
    let (client, _daemon) = daemon(&root, true).await;
    let (project, analysis) =
        create_and_read(&client, &root, "Display copies", &pictures, None).await;
    let imaging = analysis.imaging.unwrap();
    assert!(!imaging.fields.is_empty());
    assert!(imaging.fields.iter().all(|f| f.display_only));
    let save = |without: Option<bool>, revision: u64| Call::SaveImages {
        project: project.clone(),
        revision,
        assignments: Vec::new(),
        projection: ImageProjection::Projection,
        field_choice: FieldChoice::NotRecorded,
        manual_pixel_um: Some([0.5, 0.5]),
        without_brightness: without,
    };
    let refused = client
        .call::<GuidedImaging>(save(None, imaging.revision))
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("go on without brightness"));
    let saved: GuidedImaging = client
        .call(save(Some(true), imaging.revision))
        .await
        .unwrap();
    assert!(saved.settings.without_brightness);
    let analysis = read(&client, &project).await;
    assert_eq!(analysis.steps[0].status, GuidedStatus::Done);
    assert!(
        analysis.steps[0]
            .methods
            .as_deref()
            .is_some_and(|m| m.contains("no brightness"))
    );
}

#[tokio::test]
async fn the_images_folder_can_be_changed_and_read_again() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let exports = root.join("exports");
    let originals = root.join("originals");
    fs::create_dir_all(exports.join("sub")).unwrap();
    fs::create_dir(&originals).unwrap();
    fs::write(
        exports.join("sub/P01_T_field01_merged.png"),
        b"not read yet",
    )
    .unwrap();
    fs::write(originals.join("P01_T_field01.czi"), b"not read yet").unwrap();
    fs::write(originals.join("P01_N_field01.czi"), b"not read yet").unwrap();
    let sheet = root.join("samples.csv");
    fs::write(&sheet, "Sample,tissue\nP01_T,Tumour\nP01_N,Normal\n").unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "Changed folder".into(),
            folder: exports.to_string_lossy().into(),
            sheet: Some(sheet.to_string_lossy().into()),
        })
        .await
        .unwrap();
    let before = read(&client, &project).await;
    let revision = before.imaging.as_ref().unwrap().revision;
    let stale = client
        .call::<GuidedImaging>(Call::ChangeImagesFolder {
            project: project.clone(),
            revision: revision + 7,
            folder: originals.to_string_lossy().into(),
        })
        .await;
    assert!(stale.is_err());
    let changed: GuidedImaging = client
        .call(Call::ChangeImagesFolder {
            project: project.clone(),
            revision,
            folder: originals.to_string_lossy().into(),
        })
        .await
        .unwrap();
    assert_eq!(changed.revision, revision + 1);
    assert_eq!(changed.sources.len(), 2);
    assert!(changed.fields.is_empty() && changed.aside.is_empty());
    let after = read(&client, &project).await;
    let images: Vec<&str> = after
        .inputs
        .iter()
        .filter(|i| i.role == GuidedInputRole::MicroscopeImage)
        .map(|i| i.file.as_str())
        .collect();
    assert_eq!(images, ["data/P01_N_field01.czi", "data/P01_T_field01.czi"]);
    assert!(
        after
            .inputs
            .iter()
            .any(|i| i.role == GuidedInputRole::SampleSheet)
    );
    let data = Path::new(&project).join("data");
    assert!(data.join("P01_T_field01.czi").symlink_metadata().is_ok());
    assert!(
        data.join("sub").symlink_metadata().is_err(),
        "the old link and its folder go"
    );
    assert!(
        exports.join("sub/P01_T_field01_merged.png").is_file(),
        "originals stay"
    );
    assert!(after.steps.iter().all(|s| s.status == GuidedStatus::NotRun));
}
