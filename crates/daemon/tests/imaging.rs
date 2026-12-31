//! The imaging Guide with isolated readers, cell finders and signed tiles.
use crate::common;

use std::fs;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sandhill_proto::client::Client;
use sandhill_proto::skips;
use sandhill_proto::*;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Child;
use tokio::time::{sleep, timeout};

async fn daemon(root: &Path, with_python: bool) -> (Client, Child) {
    daemon_reading_with(root, with_python, None).await
}

/// With the images read by a program in place of sandhill-imaging's Python.
pub async fn daemon_reading_with(
    root: &Path,
    with_python: bool,
    reader: Option<&Path>,
) -> (Client, Child) {
    let home = root.join("home");
    fs::create_dir_all(&home).unwrap();
    let state = root.join("state");
    let mut command =
        common::subprocess::isolated_daemon(env!("CARGO_BIN_EXE_sandhilld"), &state, &home);
    command
        .env("SHELL", "/bin/bash")
        .envs(common::daemon_env(root, with_python))
        .stdin(Stdio::null())
        .stderr(fs::File::create(root.join("daemon.log")).unwrap())
        .kill_on_drop(true);
    if !with_python {
        command.env_remove("SANDHILL_TEST_PYTHON");
    }
    if let Some(reader) = reader {
        command.env("SANDHILL_TEST_PYTHON", reader);
    }
    if let Some(rscript) = std::env::var_os("SANDHILL_TEST_RSCRIPT")
        && let Some(bin) = Path::new(&rscript).parent()
    {
        command.env(
            "PATH",
            std::env::join_paths([bin, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
        );
    }
    for key in ["R_LIBS_USER", "R_LIBS_SITE"] {
        if let Some(library) = std::env::var_os(key) {
            command.env(key, library);
        }
    }
    let child = command.spawn().unwrap();
    let client = common::subprocess::connect_when_ready(
        &state.join("sandhilld.sock"),
        Duration::from_millis(25),
    )
    .await
    .unwrap();
    (client, child)
}

/// Why the image groups can't be compared here, if they can't.
pub fn no_comparison() -> Option<String> {
    let Some(rscript) = std::env::var_os("SANDHILL_TEST_RSCRIPT") else {
        return Some(skips::test_r());
    };
    let lacks = common::r_lacks(Path::new(&rscript), &["jsonlite", "ggplot2", "PubOmixR"]);
    (!lacks.is_empty()).then(|| skips::r_packages(lacks.join(", ")))
}

pub async fn finished(client: &Client, job: QuickInstalling) {
    finished_with(client, job, 0).await;
}

async fn finished_with(client: &Client, job: QuickInstalling, code: i32) {
    finished_by(client, job, code, Duration::from_secs(90)).await;
}

async fn finished_by(client: &Client, job: QuickInstalling, code: i32, limit: Duration) {
    timeout(limit, async {
        loop {
            let terminals: Vec<TerminalInfo> = client.call(Call::ListTerminals).await.unwrap();
            if let Some(t) = terminals
                .into_iter()
                .find(|t| t.id == job.job.id && !t.running)
            {
                assert_eq!(
                    t.exit.and_then(|e| e.code),
                    Some(code),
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

pub async fn read(client: &Client, project: &str) -> GuidedAnalysis {
    client
        .call(Call::GuidedRead {
            project: project.into(),
        })
        .await
        .unwrap()
}

#[tokio::test]
async fn an_unreadable_analysis_reply_names_the_record_and_parse_error() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let path = root.join(GUIDED_RECORD);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{\n  broken\n}").unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let error = client
        .call::<GuidedAnalysis>(Call::GuidedRead {
            project: root.to_string_lossy().into_owned(),
        })
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains(path.to_str().unwrap()), "{error}");
    assert!(
        error.contains("key must be a string at line 2 column 3"),
        "{error}"
    );
}

async fn tile_values(tile: ImageTile) -> Vec<f64> {
    assert_eq!(tile.encoding, "f64le");
    let data = tile_bytes(&tile).await;
    assert_eq!(data.len(), (tile.width * tile.height * 8) as usize);
    data.as_chunks::<8>()
        .0
        .iter()
        .map(|bits| f64::from_le_bytes(*bits))
        .collect()
}

async fn tile_bytes(tile: &ImageTile) -> Vec<u8> {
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
    bytes[split..].to_vec()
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
        let classical: ImagingCellToolsReview = client
            .call(Call::PlanImageCellTools {
                finder: CellFinder::Classical,
            })
            .await
            .unwrap();
        assert!(classical.models.is_empty());
        let pins = &classical.imaging.tools.pinned_packages;
        assert!(pins.iter().any(|p| p.name == "scikit-image"));
        assert!(pins.iter().any(|p| p.name == "shapely"));
        assert!(pins.iter().all(|p| !p.name.contains("torch")));
        for finder in [CellFinder::InstanSeg, CellFinder::Cellpose] {
            let add: ImagingCellToolsReview = client
                .call(Call::PlanImageCellTools { finder })
                .await
                .unwrap();
            assert!(add.imaging.tools.review.is_none());
            let model = add.models.last().unwrap();
            assert_eq!(model.sha256.len(), 64);
            assert_eq!(model.weights_sha256.len(), 64);
            if finder == CellFinder::Cellpose {
                assert!(model.licence.contains("CC BY-NC"));
            } else {
                assert_eq!(model.version, "0.1.1");
                assert_eq!(add.imaging.licences["pytorch"], "BSD-3-Clause");
                assert!(
                    add.imaging
                        .tools
                        .pinned_packages
                        .iter()
                        .any(|p| p.spec == "instanseg-torch==0.1.2")
                );
            }
        }
    }
    let wrong = client
        .call::<Value>(Call::RunImagingTools {
            review: "guessed".into(),
        })
        .await
        .unwrap_err();
    assert!(wrong.to_string().contains("Review sandhill-imaging"));
    let wrong = client
        .call::<ImageToolsUpload>(Call::ReceiveImageToolsBundle {
            review: "guessed".into(),
            size: 1,
            offset: 0,
            data: "AA==".into(),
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
    if !common::python_has(
        &python,
        &[
            "numpy",
            "scipy",
            "tifffile",
            "imagecodecs",
            "zarr",
            "PIL.Image",
        ],
    ) {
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
            pixel_for_all: false,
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
    // samples keep their states, from every choice to every other (7806fa4e,
    // a complete check: the saves make all twelve changes, starting at Not
    // recorded and ending on By staining).
    let before = read(&client, &project).await;
    let settings = before.imaging.as_ref().unwrap().settings.clone();
    assert_eq!(settings.field_choice, FieldChoice::NotRecorded);
    assert_eq!(before.steps[1].status, GuidedStatus::Done);
    let mut state = state;
    for choice in [
        FieldChoice::RandomOrFixed,
        FieldChoice::NotRecorded,
        FieldChoice::ByNuclei,
        FieldChoice::NotRecorded,
        FieldChoice::ByStaining,
        FieldChoice::RandomOrFixed,
        FieldChoice::ByNuclei,
        FieldChoice::RandomOrFixed,
        FieldChoice::ByStaining,
        FieldChoice::ByNuclei,
        FieldChoice::ByStaining,
        FieldChoice::NotRecorded,
        FieldChoice::ByStaining,
    ] {
        state = client
            .call(Call::SaveImages {
                project: project.clone(),
                revision: state.revision,
                assignments: Vec::new(),
                projection: settings.projection,
                field_choice: choice,
                manual_pixel_um: settings.manual_pixel_um,
                pixel_for_all: false,
                without_brightness: None,
            })
            .await
            .unwrap();
        assert_eq!(state.settings.field_choice, choice);
        let after = read(&client, &project).await;
        assert_eq!(after.steps[1].status, before.steps[1].status, "{choice:?}");
        assert_eq!(after.steps[2].status, before.steps[2].status, "{choice:?}");
    }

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

    let (mut follower, before) = Follower::new(&root).await;
    assert!(before.is_empty());
    let started: QuickInstalling = client
        .call(Call::CheckImages {
            project: project.clone(),
            allow_scheduler_node: false,
            author: None,
        })
        .await
        .unwrap();
    let news = follower.next().await;
    assert_eq!((&news.run, &news.end), (&started.job.id, &None));
    assert_eq!(news.guide, GuidedKind::Immunofluorescence);
    assert_eq!(news.step, Some(GuidedStepId::ImageQuality));
    assert_eq!(news.session, None);
    finished(&client, started).await;
    let end = follower.next().await.end.unwrap();
    assert_eq!(
        (end.how, end.left, end.why),
        (StepRunHow::Finished, Some(StepRunLeft::Result), None)
    );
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
            pixel_for_all: false,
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
        skips::test(skips::asked(
            "downloads of packages run",
            "SANDHILL_TEST_IMAGING_INSTALL",
        ));
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let status: Value = client.call(Call::ImageToolsProgress).await.unwrap();
    assert!(status.is_null());
    let network_limit = Duration::from_secs(600);
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    if review.tools.plan.state == ReadsToolsState::Unsupported {
        skips::test("no sandhill-imaging for this platform");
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
    finished_by(&client, make, 0, network_limit).await;
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(review.tools.plan.state, ReadsToolsState::Ready);
    assert!(review.tools.installed.is_some());
    let python = prefix.join("bin/python");
    fs::rename(&python, prefix.join("bin/python-disabled-for-repair")).unwrap();
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(review.tools.plan.state, ReadsToolsState::NeedsRepair);
    assert!(!review.tools.differences.is_empty());
    assert!(
        review.tools.problems.is_empty(),
        "{:?}",
        review.tools.problems
    );
    let repair = client
        .call(Call::RunImagingTools {
            review: review.tools.review.unwrap(),
        })
        .await
        .unwrap();
    finished_by(&client, repair, 0, network_limit).await;
    let review: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(review.tools.plan.state, ReadsToolsState::Ready);
    assert!(review.tools.installed.is_some() && python.is_file());
    let classical = || Call::PlanImageCellTools {
        finder: CellFinder::Classical,
    };
    let review: ImagingCellToolsReview = client.call(classical()).await.unwrap();
    assert!(review.models.is_empty());
    assert!(
        review.imaging.tools.problems.is_empty(),
        "{:?}",
        review.imaging.tools.problems
    );
    let setup = client
        .call(Call::RunImagingTools {
            review: review.imaging.tools.review.unwrap(),
        })
        .await
        .unwrap();
    finished_by(&client, setup, 0, network_limit).await;
    let review: ImagingCellToolsReview = client.call(classical()).await.unwrap();
    assert_eq!(review.imaging.tools.plan.state, ReadsToolsState::Ready);
    assert!(review.imaging.tools.installed.is_some());
    assert!(!prefix.join("share/sandhill-models").exists());
    let check = || Call::PlanImageCellTools {
        finder: CellFinder::InstanSeg,
    };
    let addon: ImagingCellToolsReview = client.call(check()).await.unwrap();
    assert!(
        addon.imaging.tools.problems.is_empty(),
        "{:?}",
        addon.imaging.tools.problems
    );
    let token = addon.imaging.tools.review.unwrap();
    let target = addon.bundle_target.unwrap();
    assert_eq!(target.finder, CellFinder::InstanSeg);
    let source = root.join("source");
    fs::create_dir(&source).unwrap();
    let (mac, _source) = daemon(&source, false).await;
    let download: ImageToolsDownload = mac
        .call(Call::DownloadImageToolsBundle { target })
        .await
        .unwrap();
    finished_by(&mac, download.installing, 0, network_limit).await;
    let sha = fs::read_to_string(download.checksum_file)
        .unwrap()
        .trim()
        .to_owned();
    assert_eq!(sha.len(), 64);
    let chunk = |offset, limit| Call::ReadBytes {
        path: download.path.clone(),
        offset,
        limit: Some(limit),
    };
    let metadata: FileBytes = mac.call(chunk(0, 0)).await.unwrap();
    let receive = |offset, data| Call::ReceiveImageToolsBundle {
        review: token.clone(),
        size: metadata.size,
        offset,
        data,
    };
    assert!(
        client
            .call::<ImageToolsUpload>(receive(1, "AA==".into()))
            .await
            .unwrap_err()
            .to_string()
            .contains("at byte 0")
    );
    let mut upload: ImageToolsUpload = client.call(receive(0, String::new())).await.unwrap();
    while upload.received < metadata.size {
        let part: FileBytes = mac.call(chunk(upload.received, 1024 * 1024)).await.unwrap();
        upload = client.call(receive(part.offset, part.data)).await.unwrap();
        assert!(upload.received > part.offset);
    }
    assert_eq!(upload.received, metadata.size);
    assert_eq!(
        upload,
        client.call(receive(0, String::new())).await.unwrap()
    );
    let install = |review, bundle_sha256| Call::RunImagingToolsFromFile {
        review,
        model_file: upload.path.clone(),
        bundle_sha256: Some(bundle_sha256),
    };
    let rejected = client.call(install(token, "0".repeat(64))).await.unwrap();
    finished_with(&client, rejected, 1).await;
    let status: Value = client.call(Call::ImageToolsProgress).await.unwrap();
    assert_eq!(status["failure"]["kind"], "checksum");
    assert!(!prefix.join("share/sandhill-models/instanseg.pt").exists());
    let fresh: ImagingCellToolsReview = client.call(check()).await.unwrap();
    let setup: QuickInstalling = client
        .call(install(fresh.imaging.tools.review.unwrap(), sha))
        .await
        .unwrap();
    let log = setup.log.clone();
    finished_by(&client, setup, 0, network_limit).await;
    let log = fs::read_to_string(log).unwrap();
    assert!(!log.contains("files.pythonhosted.org") && !log.contains("Downloading fluorescence"));
    let environment = prefix.ancestors().nth(3).unwrap();
    let explicit = fs::read_to_string(environment.join("sandhill-imaging-explicit.txt")).unwrap();
    assert!(
        explicit
            .lines()
            .skip(1)
            .all(|entry| entry.starts_with("file://"))
    );
    let state: ImagingCellToolsReview = client.call(check()).await.unwrap();
    assert_eq!(state.imaging.tools.plan.state, ReadsToolsState::Ready);
    assert!(state.imaging.tools.installed.is_some());
    let model = prefix.join("share/sandhill-models/instanseg.pt");
    assert!(model.is_file());
    let copy = root.join("weights-moved-for-test");
    fs::rename(&model, &copy).unwrap();
    let wrong = root.join("wrong-model");
    fs::write(&wrong, b"not the selected weights").unwrap();
    let missing: ImagingCellToolsReview = client.call(check()).await.unwrap();
    let rejected = client
        .call(Call::RunImagingToolsFromFile {
            review: missing.imaging.tools.review.unwrap(),
            model_file: wrong.to_string_lossy().into_owned(),
            bundle_sha256: None,
        })
        .await
        .unwrap();
    finished_with(&client, rejected, 1).await;
    let status: Value = client.call(Call::ImageToolsProgress).await.unwrap();
    assert_eq!(status["state"], "failed");
    assert_eq!(status["layer"], "instanseg");
    assert_eq!(status["failure"]["kind"], "checksum");
    assert!(!model.exists());
    let missing: ImagingCellToolsReview = client.call(check()).await.unwrap();
    let repair: QuickInstalling = client
        .call(Call::RunImagingToolsFromFile {
            review: missing.imaging.tools.review.unwrap(),
            model_file: copy.to_string_lossy().into_owned(),
            bundle_sha256: None,
        })
        .await
        .unwrap();
    let log = repair.log.clone();
    finished(&client, repair).await;
    let status: Value = client.call(Call::ImageToolsProgress).await.unwrap();
    assert_eq!(status["state"], "done");
    assert!(!fs::read_to_string(log).unwrap().contains("Downloading"));
    let ready: ImagingCellToolsReview = client.call(check()).await.unwrap();
    assert!(model.is_file());
    assert_eq!(ready.imaging.tools.plan.state, ReadsToolsState::Ready);
    let review: ImagingCellToolsReview = client.call(classical()).await.unwrap();
    assert_eq!(review.imaging.tools.plan.state, ReadsToolsState::Ready);
    let readers: ImagingReview = client.call(Call::PlanImagingTools).await.unwrap();
    assert_eq!(readers.tools.plan.state, ReadsToolsState::Ready);
}

#[tokio::test]
async fn the_bundle_uses_the_servers_linux_pins() {
    if std::env::var_os("SANDHILL_TEST_IMAGING_INSTALL").is_none() {
        skips::test(skips::asked(
            "downloads of packages run",
            "SANDHILL_TEST_IMAGING_INSTALL",
        ));
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (mac, _daemon) = daemon(&root, false).await;
    let target = ImageToolsBundleTarget {
        platform: ImageToolsPlatform::Linux64,
        finder: CellFinder::Classical,
    };
    let download: ImageToolsDownload = mac
        .call(Call::DownloadImageToolsBundle { target })
        .await
        .unwrap();
    finished_by(&mac, download.installing, 0, Duration::from_secs(600)).await;
    let mut bundle = zip::ZipArchive::new(fs::File::open(download.path).unwrap()).unwrap();
    let recorded: ImageToolsBundleTarget =
        serde_json::from_reader(bundle.by_name("sandhill-imaging-tools-v1.json").unwrap()).unwrap();
    assert_eq!(recorded, target);
    assert!(
        bundle
            .by_name("conda/scikit-image-0.26.0-np2py312hd613345_1.conda")
            .is_ok()
    );
    assert!(
        bundle
            .by_name("conda/scikit-image-0.26.0-np2py312h7a8c01c_1.conda")
            .is_err()
    );
    assert!(
        bundle
            .file_names()
            .all(|name| !name.unwrap().starts_with("models/"))
    );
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
    if !common::python_has(&python, &["numpy", "tifffile", "imagecodecs", "zarr"]) {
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

/// Files with a size that is the microscope's, and files with a printed
/// page's, as each program writes them (Juanjose, 2026-12-26, Q1848).
const SIZED_TIFFS: &str = r#"
import sys
from pathlib import Path
import numpy as np
import tifffile
pixels = np.arange(24 * 32, dtype=np.uint16).reshape(24, 32)

def imagej(unit, tag, resolution):
    text = f'ImageJ=1.54p\nunit={unit}\nmin=0.0\nmax=1.0\n'
    return dict(description=text, metadata=None, resolution=(resolution, resolution), resolutionunit=tag)

def plain(tag, resolution):
    return dict(metadata=None, resolution=(resolution, resolution), resolutionunit=tag)

def ome(um):
    return dict(metadata={'axes': 'YX', 'PhysicalSizeX': um, 'PhysicalSizeY': um})

for name, options in {
    'ome.ome.tif': ome(0.5), 'ome-large.ome.tif': ome(12.0),
    'ome-and-dpi.ome.tif': {**ome(0.5), 'resolution': (300, 300), 'resolutionunit': 'INCH'},
    'dpi.ome.tif': {'metadata': {'axes': 'YX'}, 'resolution': (300, 300), 'resolutionunit': 'INCH'},
    'imagej.tif': imagej('\\u00B5m', 1, (4, 2)), 'imagej-micron.tif': imagej('micron', 1, (4, 2)),
    'imagej-large.tif': imagej('um', 1, (1, 12)), 'imagej-cm-tag.tif': imagej('um', 3, (20000, 1)),
    'imagej-inch.tif': imagej('inch', 2, (300, 1)), 'imagej-cm.tif': imagej('cm', 3, (118, 1)),
    'imagej-no-unit.tif': imagej('pixel', 1, (1, 1)),
    'fine-cm.tif': plain(3, (20000, 1)), 'dpi-72.tif': plain(2, (72, 1)),
    'dpi-300.tif': plain(2, (300, 1)), 'dpi-2400.tif': plain(2, (2400, 1)),
    'nothing.tif': plain(1, (1, 1)),
}.items():
    tifffile.imwrite(Path(sys.argv[1])/name, pixels, **options)
"#;

#[tokio::test]
async fn a_print_resolution_is_no_pixel_size() {
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let files = root.join("tiffs");
    fs::create_dir(&files).unwrap();
    let made = common::python_command(&python)
        .args(["-c", SIZED_TIFFS])
        .arg(&files)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{said}");
    let (client, _daemon) = daemon(&root, true).await;
    for (name, size) in [
        ("ome.ome.tif", Some((0.5, PixelFrom::Ome))),
        ("ome-large.ome.tif", Some((12.0, PixelFrom::Ome))),
        ("ome-and-dpi.ome.tif", Some((0.5, PixelFrom::Ome))),
        ("dpi.ome.tif", None),
        ("imagej.tif", Some((0.5, PixelFrom::ImageJ))),
        ("imagej-micron.tif", Some((0.5, PixelFrom::ImageJ))),
        ("imagej-large.tif", Some((12.0, PixelFrom::ImageJ))),
        ("imagej-cm-tag.tif", Some((0.5, PixelFrom::ImageJ))),
        ("imagej-inch.tif", None),
        ("imagej-cm.tif", None),
        ("imagej-no-unit.tif", None),
        ("fine-cm.tif", Some((0.5, PixelFrom::Resolution))),
        ("dpi-72.tif", None),
        ("dpi-300.tif", None),
        ("dpi-2400.tif", None),
        ("nothing.tif", None),
    ] {
        let source = ImageSource::File {
            path: files.join(name).to_string_lossy().into(),
            series: 0,
        };
        let opened = client.call(Call::OpenImage { source }).await.unwrap();
        let ImageOpen::Ready { fields, .. } = opened else {
            panic!("{name}: {opened:?}")
        };
        let read = [fields[0].pixel_x_um, fields[0].pixel_y_um];
        let um = size.map(|(um, _)| um);
        let near = |read: Option<f64>| match (read, um) {
            (Some(read), Some(um)) => (read - um).abs() < 1e-6,
            (read, um) => read == um,
        };
        assert!(read.into_iter().all(near), "{name}: {read:?}, not {um:?}");
        assert_eq!(fields[0].pixel_from, size.map(|(_, from)| from), "{name}");
    }

    // In an analysis: one image has none, the other ImageJ's own 12 µm.
    let folder = root.join("two");
    fs::create_dir(&folder).unwrap();
    fs::copy(files.join("dpi-300.tif"), folder.join("P01.tif")).unwrap();
    fs::copy(files.join("imagej-large.tif"), folder.join("P02.tif")).unwrap();
    let (project, analysis) = create_and_read(&client, &root, "Sized", &folder, None).await;
    let img = analysis.imaging.unwrap();
    let save = |revision, typed: Option<f64>, pixel_for_all| Call::SaveImages {
        project: project.clone(),
        revision,
        assignments: img
            .fields
            .iter()
            .map(|field| ImageAssignment {
                field: field.id.clone(),
                sample: field.sample.clone(),
                role: field.role,
            })
            .collect(),
        projection: img.settings.projection,
        field_choice: img.settings.field_choice,
        manual_pixel_um: typed.map(|um| [um, um]),
        pixel_for_all,
        without_brightness: None,
    };
    let sizes = |state: &GuidedImaging| -> Vec<Option<f64>> {
        let size = |f| state.settings.pixel_um(f)[0];
        state.fields.iter().map(size).collect()
    };
    let refused = client.call::<Value>(save(img.revision, None, false)).await;
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("Enter the pixel size"), "{refused}");
    let typed: GuidedImaging = client
        .call(save(img.revision, Some(0.5), false))
        .await
        .unwrap();
    assert_eq!(sizes(&typed), [Some(0.5), Some(12.0)]);
    let methods = read(&client, &project).await.steps[0].methods.clone();
    let methods = methods.unwrap();
    assert!(
        methods.contains("The pixel size of one image, 0.5 µm, was typed in"),
        "{methods}"
    );
    let every: GuidedImaging = client
        .call(save(typed.revision, Some(0.5), true))
        .await
        .unwrap();
    assert_eq!(
        sizes(&every),
        [Some(0.5), Some(0.5)],
        "the typed one wins when it is for every image"
    );
    let table = fs::read_to_string(Path::new(&project).join(IMAGE_FIELDS)).unwrap();
    assert!(!table.contains("\t12\t"), "{table}");

    // The same analysis as an older Sandhill left it.
    let record = Path::new(&project).join(GUIDED_RECORD);
    let mut old: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    old["imaging"]["settings"]["manual_pixel_um"] = Value::Null;
    old["imaging"]["settings"]["pixel_for_all"] = false.into();
    for (field, um) in [(0, 25400.0 / 300.0), (1, 12.0)] {
        let field = &mut old["imaging"]["fields"][field];
        field.as_object_mut().unwrap().remove("pixel_from");
        (field["pixel_x_um"], field["pixel_y_um"]) = (um.into(), um.into());
    }
    fs::write(&record, old.to_string()).unwrap();
    let older = read(&client, &project).await;
    assert_eq!(older.steps[0].status, GuidedStatus::OutOfDate);
    let why = older.steps[0].why.clone().unwrap();
    assert!(
        why.contains("84.67 µm per pixel, which looks like a print resolution (dpi)"),
        "{why}"
    );
    let job: QuickInstalling = client
        .call(Call::ReadImages {
            project: project.clone(),
            allow_scheduler_node: false,
            channel_endings: None,
        })
        .await
        .unwrap();
    finished(&client, job).await;
    let again = read(&client, &project).await;
    assert_eq!(
        sizes(again.imaging.as_ref().unwrap()),
        [None, Some(12.0)],
        "read again, ImageJ's own size is back and the print resolution gone"
    );
    let why = again.steps[0].why.as_deref().unwrap_or_default();
    assert!(
        why.starts_with("The pixel size read from the files changed"),
        "{why}"
    );
}

/// Who hears of the runs without having a project open.
struct Follower {
    _client: Client,
    told: tokio::sync::mpsc::UnboundedReceiver<AppRequest>,
}

impl Follower {
    async fn new(root: &Path) -> (Self, Vec<StepRunNews>) {
        let mut client = Client::connect_unix(&root.join("state/sandhilld.sock"))
            .await
            .unwrap();
        let told = client.take_requests().unwrap();
        let runs = client.call(Call::FollowStepRuns).await.unwrap();
        let _client = client;
        (Self { _client, told }, runs)
    }

    async fn next(&mut self) -> StepRunNews {
        let told = timeout(Duration::from_secs(30), self.told.recv()).await;
        let told = told.expect("there is news").expect("the daemon is there");
        assert_eq!(told.method, STEP_RUN_NEWS);
        serde_json::from_value(told.params).unwrap()
    }
}

/// A step's job that an earlier daemon started: it is told of all the same,
/// as is the analyst's Stop, until a window opens its project.
#[tokio::test]
async fn an_image_steps_job_is_told_until_its_project_opens() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let images = root.join("images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("P01_T_field01.png"), b"not read yet").unwrap();
    let (client, mut child) = daemon(&root, false).await;
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "Tumours".into(),
            folder: images.to_string_lossy().into(),
            sheet: None,
        })
        .await
        .unwrap();
    let title = "Find cells in microscope images";
    let job: TerminalInfo = client
        .call(Call::StartJob {
            project: Some(project.clone()),
            cwd: None,
            job: stand_in(&root, title, "exec /bin/sleep 60"),
        })
        .await
        .unwrap();
    child.kill().await.unwrap();
    let (client, _daemon) = daemon(&root, false).await;

    let (mut follower, before) = Follower::new(&root).await;
    assert_eq!(before.len(), 1, "{before:?}");
    let news = &before[0];
    assert_eq!((&news.run, &news.project), (&job.id, &project));
    assert_eq!(
        (news.step, &news.end),
        (Some(GuidedStepId::FindCells), &None)
    );
    let stop = Call::StopTerminal {
        terminal: job.id.clone(),
    };
    client.call::<Value>(stop).await.unwrap();
    let end = follower.next().await.end.unwrap();
    // Never run before, so there is nothing to say of what it left.
    assert_eq!((end.how, end.left), (StepRunHow::Stopped, None));
    let (_later, still) = Follower::new(&root).await;
    assert!(still[0].end.is_some(), "{still:?}");

    let opens = Call::CurrentStepRun {
        project: project.clone(),
    };
    client.call::<Value>(opens).await.unwrap();
    assert!(follower.next().await.gone);
    let (_later, none) = Follower::new(&root).await;
    assert!(none.is_empty(), "{none:?}");
}

/// A program that the daemon takes for one of the step's jobs, by its title.
fn stand_in(root: &Path, title: &str, script: &str) -> JobSpec {
    use std::os::unix::fs::PermissionsExt;
    let path = root.join(title);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    JobSpec {
        path: Some(path.to_string_lossy().into_owned()),
        command: None,
    }
}

/// How a step's job ended is told once it has written its result.
#[tokio::test]
async fn an_image_steps_result_is_told_with_its_end() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let images = root.join("images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("P01_T_field01.png"), b"not read yet").unwrap();
    let (client, mut child) = daemon(&root, false).await;
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "Tumours".into(),
            folder: images.to_string_lossy().into(),
            sheet: None,
        })
        .await
        .unwrap();
    // The job puts this in place of the record, as Image quality's does.
    let record = Path::new(&project).join(GUIDED_RECORD);
    let mut result: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let steps = result["steps"].as_array_mut().unwrap();
    let quality = steps.iter_mut().find(|step| step["id"] == "image-quality");
    quality.unwrap()["status"] = "done".into();
    let (written, go) = (root.join("result.json"), root.join("go"));
    fs::write(&written, result.to_string()).unwrap();
    let script = format!(
        "while [ ! -e '{}' ]; do sleep 0.05; done\ncp '{}' '{}'",
        go.display(),
        written.display(),
        record.display()
    );
    let job: TerminalInfo = client
        .call(Call::StartJob {
            project: Some(project.clone()),
            cwd: None,
            job: stand_in(&root, "Check microscope images", &script),
        })
        .await
        .unwrap();
    child.kill().await.unwrap();
    let (_client, _daemon) = daemon(&root, false).await;
    let (mut follower, before) = Follower::new(&root).await;
    assert_eq!(before.len(), 1, "{before:?}");
    assert_eq!((&before[0].run, &before[0].end), (&job.id, &None));
    assert_eq!(before[0].step, Some(GuidedStepId::ImageQuality));
    fs::write(&go, b"").unwrap();
    let end = follower.next().await.end.unwrap();
    assert_eq!(
        (end.how, end.left, end.why),
        (StepRunHow::Finished, Some(StepRunLeft::Result), None)
    );
}

/// An image job for an analysis that another one has the folder of, or that
/// was renamed, saves nothing and says why.
#[tokio::test]
async fn an_image_job_stays_with_its_analysis() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let images = root.join("images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("P01_T_field01.png"), b"not read yet").unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let project: String = client
        .call(Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: "Tumours".into(),
            folder: images.to_string_lossy().into(),
            sheet: None,
        })
        .await
        .unwrap();
    // The number is made as the project opens.
    let opens = Call::CurrentStepRun {
        project: project.clone(),
    };
    client.call::<Value>(opens).await.unwrap();
    let file = Path::new(&project).join(".sandhill/analysis-number");
    let number = fs::read_to_string(&file).unwrap();
    let record = fs::read(Path::new(&project).join(GUIDED_RECORD)).unwrap();
    let job = async |number: &str| {
        let work = serde_json::json!({"Images": ["Quality", project, null, number]});
        let ran = tokio::process::Command::new(env!("CARGO_BIN_EXE_sandhilld"))
            .arg("install-worker")
            .arg(root.join("installs.json"))
            .arg(work.to_string())
            .env("HOME", root.join("home"))
            .output()
            .await
            .unwrap();
        assert!(!ran.status.success());
        String::from_utf8_lossy(&[ran.stdout, ran.stderr].concat()).into_owned()
    };
    // Its own goes on to what else it needs.
    let own = job(&number).await;
    assert!(!own.contains("Nothing was saved"), "{own}");
    let other = job("another").await;
    assert!(other.contains("another one has its folder now"), "{other}");
    let at = Path::new(&project);
    assert_eq!(fs::read(at.join(GUIDED_RECORD)).unwrap(), record);
    fs::rename(at, root.join("Kidneys")).unwrap();
    let gone = job(&number).await;
    assert!(gone.contains("was renamed or moved"), "{gone}");
    assert!(!at.exists());
}

/// No image step begins with an agent's name when the analyst pressed Run
/// on no card for it (Q1324), whatever else the step lacks.
#[tokio::test]
async fn no_image_step_begins_for_an_agent_without_its_card() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let images = root.join("images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("P01_T_field01.png"), b"not read yet").unwrap();
    let (client, _daemon) = daemon(&root, false).await;
    let made = Call::CreateImaging {
        parent: root.to_string_lossy().into(),
        name: "Tumours".into(),
        folder: images.to_string_lossy().into(),
        sheet: None,
    };
    let project: String = client.call(made).await.unwrap();
    let steps = |author: Option<sandhill_proto::GuideAuthor>| {
        [
            Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: true,
                author: author.clone(),
            },
            Call::FindImageCells {
                project: project.clone(),
                revision: 0,
                settings: Default::default(),
                trial: false,
                replace_fixes: false,
                allow_scheduler_node: true,
                author: author.clone(),
            },
            Call::CompareImageGroups {
                project: project.clone(),
                revision: 0,
                comparison: Default::default(),
                allow_scheduler_node: true,
                author,
            },
        ]
    };
    let refused = async |call| client.call::<Value>(call).await.unwrap_err().to_string();
    let codex = sandhill_proto::GuideAuthor {
        agent: "Codex".into(),
        conversation: "one".into(),
        model: None,
    };
    for step in steps(Some(codex)) {
        let why = refused(step).await;
        assert!(why.contains("Nobody pressed Run"), "{why}");
    }
    // The analyst's own say what the step still needs.
    for step in steps(None) {
        let why = refused(step).await;
        assert!(!why.contains("Nobody pressed Run"), "{why}");
    }
}

/// A step that a newer Sandhill began holds back the image steps of its
/// analysis, and Clean Up; another analysis is free.
#[tokio::test]
async fn a_newer_sandhills_step_holds_back_the_image_steps() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let images = root.join("images");
    fs::create_dir(&images).unwrap();
    fs::write(images.join("P01_T_field01.png"), b"not read yet").unwrap();
    let (client, mut child) = daemon(&root, false).await;
    let mut projects = Vec::new();
    for name in ["Tumours", "Kidneys"] {
        let made = Call::CreateImaging {
            parent: root.to_string_lossy().into(),
            name: name.into(),
            folder: images.to_string_lossy().into(),
            sheet: None,
        };
        projects.push(client.call::<String>(made).await.unwrap());
    }
    child.kill().await.unwrap();
    let run = root.join("state/step-runs/0123456789abcdef0123456789abcdef");
    fs::create_dir_all(&run).unwrap();
    let newer = serde_json::json!({"version": 1000, "project": projects[0]}).to_string();
    fs::write(run.join("run.json"), &newer).unwrap();

    let (client, _daemon) = daemon(&root, false).await;
    let refused = async |call| client.call::<Value>(call).await.unwrap_err().to_string();
    let check = |project: &String| Call::CheckImages {
        project: project.clone(),
        allow_scheduler_node: true,
        author: None,
    };
    let why = refused(check(&projects[0])).await;
    assert!(why.contains("A newer Sandhill began a step"), "{why}");
    let other = client.call::<Value>(check(&projects[1])).await;
    let other = other.map_or_else(|why| why.to_string(), |_| String::new());
    assert!(!other.contains("newer Sandhill"), "{other}");
    let clean = Call::CleanStorage {
        categories: vec!["history".into()],
    };
    let why = refused(clean).await;
    assert!(why.contains("not saved in its project"), "{why}");
    assert_eq!(fs::read_to_string(run.join("run.json")).unwrap(), newer);
}

#[track_caller]
fn readers(python: &Path) -> bool {
    let modules = ["numpy", "tifffile", "imagecodecs", "zarr", "PIL.Image"];
    common::python_has(python, &modules)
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

/// 8-bit TIFFs with a colour table (Juanjose, 2026-12-26, Q1848): a table
/// that only draws one channel in shades of a colour leaves a microscope's
/// channel, beside a grey one too. Other tables stay pictures for display,
/// and their channel files join all the same.
#[tokio::test]
async fn channel_files_with_a_colour_table_join() {
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let write = r#"
import sys
from pathlib import Path
import numpy as np
import tifffile
ramp, none = np.arange(256) * 256, np.zeros(256, int)
grey, green = np.stack([ramp] * 3), np.stack([none, ramp, none])
fire = np.stack([ramp, ramp, np.roll(ramp, 128)])
rng = np.random.default_rng(6)
def save(folder, name, table):
    pixels = rng.integers(0, 256, size=(26, 34), dtype=np.uint8)
    options = {} if table is None else dict(photometric='palette', colormap=table.astype(np.uint16))
    tifffile.imwrite(Path(sys.argv[1]) / folder / name, pixels, metadata=None, **options)
for folder, tables in {'shades': (grey, green), 'beside': (None, green), 'fire': (fire, fire)}.items():
    (Path(sys.argv[1]) / folder).mkdir()
    for field in ['P01', 'P02']:
        save(folder, f'{field}f00d0.tif', tables[0])
        save(folder, f'{field}f00d2.tif', tables[1])
"#;
    let made = common::python_command(&python)
        .args(["-c", write])
        .arg(&root)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{said}");
    let (client, _daemon) = daemon(&root, true).await;
    for (folder, display) in [("shades", false), ("beside", false), ("fire", true)] {
        let name = format!("{folder} analysis");
        let endings = Some(vec!["d0".into(), "d2".into()]);
        let files = root.join(folder);
        let (project, analysis) = create_and_read(&client, &root, &name, &files, endings).await;
        let imaging = analysis.imaging.unwrap();
        // The picture on screen has the saved pictures' colours.
        let source = ImageSource::Analysis {
            project,
            field: imaging.fields[0].id.clone(),
        };
        let opened = client.call(Call::OpenImage { source }).await.unwrap();
        let ImageOpen::Ready { fields, .. } = opened else {
            panic!("{folder}: {opened:?}")
        };
        let drawn = fields[0].channels.iter().map(|c| c.colour.clone().unwrap());
        let drawn: Vec<_> = drawn.collect();
        assert_eq!(drawn, ["#39df69", "#db67f5"], "{folder}");
        assert_eq!(drawn, [0, 1].map(|i| imaging.channel_colour(i)), "{folder}");
        assert_eq!(imaging.fields.len(), 2, "{folder}: {:?}", imaging.aside);
        assert_eq!(imaging.aside, [], "{folder}");
        for field in &imaging.fields {
            let names = field.channels.iter().map(|c| c.name.as_deref());
            let names: Vec<_> = names.collect();
            assert_eq!(names, [Some("d0"), Some("d2")], "{folder}");
            assert_eq!(field.display_only, display, "{folder}");
        }
    }
}

/// The scale bar's µ was an empty box in the pictures for the paper, and a
/// marker's Greek letter too (Juanjose, 2026-12-26, Q1848).
#[test]
fn the_paper_pictures_font_has_every_sign() {
    let Some(python) = common::python() else {
        return;
    };
    if !common::python_has(&python, &["numpy", "matplotlib", "PIL.Image"]) {
        return;
    }
    let draws = r#"
import sys
from pathlib import Path
from PIL import Image, ImageDraw
exec(Path(sys.argv[1]).read_text())
font = paper_font(20)
def drawn(sign):
    image = Image.new('L', (40, 40))
    ImageDraw.Draw(image).text((5, 5), sign, font=font, fill=255)
    return image.tobytes()
print(''.join(sign for sign in 'µμ²³−≥≤αβγδκΔ°×±′–’' if drawn(sign) == drawn('\uffff')))
"#;
    let cells = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/quick/images/cells.py");
    let drawn = common::python_command(&python)
        .args(["-c", draws])
        .arg(cells)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&drawn.stderr);
    assert!(drawn.status.success(), "{said}");
    let boxes = String::from_utf8_lossy(&drawn.stdout);
    assert_eq!(boxes.trim(), "", "signs drawn as an empty box");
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
        pixel_for_all: false,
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

#[tokio::test]
async fn cells_and_markers_from_synthetic_images_to_the_report() {
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    if !common::python_has(&python, &["scipy", "skimage", "shapely", "matplotlib"]) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("made-up-cells");
    fs::create_dir(&originals).unwrap();
    let script = r#"
import sys
from pathlib import Path
import numpy as np
import tifffile
out = Path(sys.argv[1])
y, x = np.mgrid[:112,:144]
coords = [(24,26), (52,26), (80,26), (108,26), (24,70), (52,70), (80,70), (108,70)]
for sample in range(7):
    for field in range(2 if sample < 6 else 1):
        image = np.full((2,3,112,144), 38, dtype=np.uint16)
        for i, (cx,cy) in enumerate(coords):
            rr = (x-cx)**2 + (y-cy)**2
            image[:,0,rr < 49] = 2250 - rr[rr < 49]*14
            a = (i < (sample % 3 + 1 + (3 if sample >= 3 else 0)) and sample < 6)
            b = a
            for z in range(2):
                image[z,1,rr < 100] = 50 + 300*a + 4*i + z*12
                image[z,2,rr < 100] = 47 + 240*b + 3*i + z*10
        name = f'S{sample}_field{field+1:02}' if sample < 6 else 'Negative_field01'
        tifffile.imwrite(out / (name+'.ome.tif'), image, metadata={
            'axes':'ZCYX','PhysicalSizeX':.72,'PhysicalSizeY':.72,'PhysicalSizeZ':1.,
            'Channel':{'Name':['DAPI','Green','Red']},
            'Plane':{'ExposureTime':[100 if sample < 3 else 200]*6,'ExposureTimeUnit':['ms']*6}})
"#;
    let generated = common::python_command(&python)
        .args(["-c", script])
        .arg(&originals)
        .output()
        .unwrap();
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    let (client, _daemon) = daemon(&root, true).await;
    let (real_project, first) =
        create_and_read(&client, &root, "Cells and markers", &originals, None).await;
    let alias = root.join("Shortcut to the analysis");
    std::os::unix::fs::symlink(&real_project, &alias).unwrap();
    let project = alias.to_str().unwrap().to_owned();
    assert_eq!(read(&client, &project).await.imaging, first.imaging);
    let call = |analysis: &GuidedAnalysis| analysis.imaging.as_ref().unwrap().revision;
    let initial = first.imaging.as_ref().unwrap();
    let assignments = initial
        .fields
        .iter()
        .filter(|f| f.name.contains("Negative"))
        .map(|f| ImageAssignment {
            field: f.id.clone(),
            sample: "Negative".into(),
            role: ImageRole::NoPrimary,
        })
        .collect();
    let img: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: call(&first),
            assignments,
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::RandomOrFixed,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let markers = [
        ("DAPI", ImageChannelUse::Nuclei),
        ("PCNA", ImageChannelUse::Marker),
        ("M2", ImageChannelUse::Marker),
    ]
    .into_iter()
    .map(|(name, use_as)| ImageMarker {
        marker: name.into(),
        use_as,
        colour: None,
        source_channels: Default::default(),
    })
    .collect();
    let img: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: img.revision,
            markers,
        })
        .await
        .unwrap();
    let channels = &read(&client, &project).await.steps[1].facts;
    assert_eq!(
        channels["suggested_compartments"][0],
        serde_json::json!({"channel":1,"compartment":"nucleus","guess":true})
    );
    assert_eq!(channels["suggested_compartments"][1]["guess"], false);
    let img: GuidedImaging = client
        .call(Call::SetImageCellMarkers {
            project: project.clone(),
            revision: img.revision,
            markers: vec![
                CellMarkerUse {
                    channel: 1,
                    compartment: CellCompartment::WholeCell,
                },
                CellMarkerUse {
                    channel: 2,
                    compartment: CellCompartment::Nucleus,
                },
            ],
        })
        .await
        .unwrap();
    let mut samples = img.samples.clone();
    samples.unit = Some(ImageSampleUnit::Person);
    samples.group_factor = Some("Condition".into());
    for row in &mut samples.rows {
        let i: u32 = row.sample.trim_start_matches('S').parse().unwrap();
        row.factors.insert(
            "Condition".into(),
            if i < 3 { "Control" } else { "Treated" }.into(),
        );
        row.factors.insert("Pair".into(), (i % 3).to_string());
    }
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: img.revision,
            samples,
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: false,
                author: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let qualified = read(&client, &project).await;
    let settings = FindCellSettings {
        finder: CellFinder::Classical,
        preparation: CellPreparation::Culture,
        min_nucleus_um2: 5.0,
        growth_um: 1.0,
        ..Default::default()
    };
    let find = |revision, settings, trial, replace_fixes| Call::FindImageCells {
        project: project.clone(),
        revision,
        settings,
        trial,
        replace_fixes,
        allow_scheduler_node: false,
        author: None,
    };
    finished(
        &client,
        client
            .call(find(call(&qualified), settings.clone(), true, false))
            .await
            .unwrap(),
    )
    .await;
    let trial = read(&client, &project).await;
    assert_eq!(trial.steps[4].status, GuidedStatus::NotRun);
    assert_eq!(
        trial.steps[4].facts["trial"]["fields"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    let empty = FindCellSettings {
        min_nucleus_um2: 100_000.0,
        ..settings.clone()
    };
    finished_with(
        &client,
        client
            .call(find(call(&trial), empty, true, false))
            .await
            .unwrap(),
        1,
    )
    .await;
    let progress: Value = client
        .call(Call::ImageCellProgress {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(progress["state"], "failed");
    assert_eq!(progress["failure"]["kind"], "no_cells");
    assert_eq!(
        read(&client, &project).await.steps[4].facts,
        trial.steps[4].facts
    );
    assert_eq!(trial.steps[4].facts["can_try_other_fields"], true);
    finished(
        &client,
        client
            .call(Call::TryOtherImageFields {
                project: project.clone(),
                revision: call(&trial),
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let other = read(&client, &project).await;
    let previous = trial.steps[4].facts["trial"]["fields"].as_array().unwrap();
    let next = other.steps[4].facts["trial"]["fields"].as_array().unwrap();
    assert_eq!(next.len(), 3);
    assert!(
        next.iter()
            .all(|n| !previous.iter().any(|p| n["field"] == p["field"]))
    );
    assert_eq!(
        other.steps[4].facts["trial"]["settings"],
        trial.steps[4].facts["trial"]["settings"]
    );
    let job: QuickInstalling = client
        .call(find(call(&other), settings.clone(), false, false))
        .await
        .unwrap();
    // A second window that used the real path can watch the same running job.
    timeout(Duration::from_secs(5), async {
        loop {
            let running: Value = client
                .call(Call::ImageCellProgress {
                    project: real_project.clone(),
                })
                .await
                .unwrap();
            if running["trial"] == false {
                assert_eq!(running["state"], "running");
                break;
            }
            sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    finished(&client, job).await;
    let found = read(&client, &project).await;
    assert!(
        found.steps[5].facts["bleed_through"]
            .as_array()
            .unwrap()
            .iter()
            .any(|entry| entry["channels"] == serde_json::json!([1, 2]))
    );
    // A real finder export uses one UUID per label and retains the
    // extents of the cell and nucleus through the QuPath exchange.
    let field_id = found.steps[4].facts["full"]["fields"][0]["field"]
        .as_str()
        .unwrap()
        .to_owned();
    let exported: Value = client
        .call(Call::ExportImageQuPath {
            project: project.clone(),
            revision: call(&found),
            field: field_id,
            include: Default::default(),
        })
        .await
        .unwrap();
    let path = Path::new(&project).join(exported["geojson"].as_str().unwrap());
    let features: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let features = features["features"].as_array().unwrap();
    assert_eq!(features.len(), 8);
    assert!(
        features
            .iter()
            .all(|cell| cell["nucleusGeometry"].is_object()
                && uuid::Uuid::parse_str(cell["id"].as_str().unwrap()).is_ok())
    );
    let job_progress: Value = client
        .call(Call::ImageCellProgress {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(job_progress["state"], "done");
    assert_eq!(job_progress["device"], "cpu");
    assert_eq!(job_progress["fields"].as_array().unwrap().len(), 13);
    let facts = &found.steps[4].facts["full"];
    assert_eq!(facts["device"], "cpu");
    assert_eq!(facts["fields"].as_array().unwrap().len(), 13);
    assert!(
        facts["fields"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["cells"] == 8)
    );
    let found_table = |revision| Call::ReadImageFoundCells {
        project: project.clone(),
        revision,
    };
    let summary: ImageFoundCells = client.call(found_table(call(&found))).await.unwrap();
    let csv = fs::read_to_string(alias.join(&summary.cells_table)).unwrap();
    assert_eq!(csv.lines().count(), 13 * 8 + 1);
    let headers = csv.lines().next().unwrap();
    assert!(headers.starts_with("field,sample,role,cell,"));
    assert!(headers.contains("nucleus_area_um2") && headers.contains("mean_1,median_1"));
    assert!(!headers.contains("positive_"));
    assert_eq!(summary.min_nucleus_um2, 5.0);
    assert_eq!(summary.nucleus_sizes.len(), 13);
    for histogram in &summary.nucleus_sizes {
        assert_eq!(histogram.counts.iter().sum::<u64>(), 8);
        assert_eq!(histogram.edges_um2.len(), histogram.counts.len() + 1);
        assert!(histogram.edges_um2.windows(2).all(|pair| pair[0] < pair[1]));
    }
    assert_eq!(
        summary,
        client.call(found_table(call(&found))).await.unwrap()
    );

    let patch: CellPatch =
        serde_json::from_value(found.steps[5].facts["manual_patches"][0].clone()).unwrap();
    let field = patch.field.clone();
    let outline = |threshold| Call::ReadImageOutlines {
        project: project.clone(),
        field: field.clone(),
        trial: false,
        x: 0,
        y: 0,
        level: 0,
        threshold,
        second_threshold: None,
        classical_trial: false,
    };
    let tile: ImageTile = client.call(outline(None)).await.unwrap();
    assert_eq!(
        (tile.encoding.as_str(), tile.width, tile.height),
        ("u32le", 144, 112)
    );
    let bytes = tile_bytes(&tile).await;
    let at = |x: usize, y: usize| u32::from_le_bytes(bytes.as_chunks::<4>().0[y * 144 + x]);
    assert_eq!(at(24, 26) & 15, 1);
    assert_ne!(at(24, 26) >> 4, 0);
    assert_ne!(at(24, 26) >> 4, at(52, 26) >> 4);
    let nucleus: ImageTile = client
        .call(Call::ReadImageNucleusOutlines {
            project: project.clone(),
            field: field.clone(),
            trial: false,
            classical_trial: false,
            level: 0,
            x: 0,
            y: 0,
            threshold: None,
            second_threshold: None,
        })
        .await
        .unwrap();
    let nuc_bytes = tile_bytes(&nucleus).await;
    let nucleus_at =
        |x: usize, y: usize| u32::from_le_bytes(nuc_bytes.as_chunks::<4>().0[y * 144 + x]);
    assert_eq!(nucleus_at(24, 26) >> 4, at(24, 26) >> 4);
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .zip(nuc_bytes.as_chunks::<4>().0)
            .any(|(cell, nucleus)| u32::from_le_bytes(*cell) >> 4 > 0
                && u32::from_le_bytes(*nucleus) == 0)
    );
    let details = |cell| Call::ReadImageCellDetails {
        project: project.clone(),
        revision: call(&found),
        field: field.clone(),
        cell,
        trial: false,
        classical_trial: false,
    };
    let detail: ImageCellDetails = client.call(details(at(24, 26) >> 4)).await.unwrap();
    assert!(detail.area_um2 > detail.nucleus_area_um2.unwrap());
    assert_eq!(detail.mean.keys().copied().collect::<Vec<_>>(), [1, 2]);
    assert!(detail.excluded.is_none());
    assert!(
        client
            .call::<Option<ImageCellDetails>>(details(99999))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|b| u32::from_le_bytes(*b) & 8 > 0)
    );
    let refreshed: GuidedImaging = client
        .call(Call::RefreshImageCheckPatches {
            project: project.clone(),
            revision: call(&found),
        })
        .await
        .unwrap();
    let new_patches = read(&client, &project).await;
    assert_ne!(
        new_patches.steps[5].facts["patches"],
        found.steps[5].facts["patches"]
    );
    assert_eq!(
        new_patches.steps[5].facts["manual_patches"],
        found.steps[5].facts["manual_patches"]
    );
    assert_eq!(new_patches.steps[4].facts, found.steps[4].facts);
    let edit = |rev, corrections| Call::EditImageCells {
        project: project.clone(),
        revision: rev,
        field: field.clone(),
        corrections,
    };
    let rows = |analysis: &GuidedAnalysis| {
        let entry = analysis.steps[4].facts["full"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["field"] == field)
            .unwrap();
        let csv = fs::read_to_string(
            Path::new(&project)
                .join(entry["folder"].as_str().unwrap())
                .join("cells.csv"),
        )
        .unwrap();
        let mut lines = csv.lines();
        let keys: Vec<_> = lines.next().unwrap().split(',').collect();
        lines
            .map(|line| {
                let values: std::collections::BTreeMap<_, _> = keys
                    .iter()
                    .zip(line.split(','))
                    .map(|(key, value)| (key.to_string(), value.to_string()))
                    .collect();
                (values["cell"].parse::<u32>().unwrap(), values)
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = rows(&found);
    let [left, right, split] = [at(52, 26) >> 4, at(80, 26) >> 4, at(108, 26) >> 4];
    let merged: GuidedImaging = client
        .call(edit(
            refreshed.revision,
            vec![CellCorrection::Merge {
                cells: [left, right],
            }],
        ))
        .await
        .unwrap();
    let merged_state = read(&client, &project).await;
    let merged_rows = rows(&merged_state);
    let area = |values: &std::collections::BTreeMap<String, String>| {
        values["area_um2"].parse::<f64>().unwrap()
    };
    assert!(!merged_rows.contains_key(&right));
    assert!(
        (area(&merged_rows[&left]) - area(&before[&left]) - area(&before[&right])).abs() < 1e-6
    );
    assert_ne!(merged_rows[&left]["mean_1"], before[&left]["mean_1"]);
    let invalid: Result<GuidedImaging, _> = client
        .call(edit(
            merged.revision,
            vec![CellCorrection::Split {
                cell: split,
                line: [[108., 26.], [108., 29.]],
            }],
        ))
        .await;
    assert!(
        invalid
            .unwrap_err()
            .to_string()
            .contains("all the way across")
    );
    let divided: GuidedImaging = client
        .call(edit(
            merged.revision,
            vec![CellCorrection::Split {
                cell: split,
                line: [[108., 12.], [108., 40.]],
            }],
        ))
        .await
        .unwrap();
    let divided_state = read(&client, &project).await;
    let ids = &divided_state.steps[5].facts["corrections"][&field][1]["result_cells"];
    let split_new = ids[1].as_u64().unwrap() as u32;
    let divided_rows = rows(&divided_state);
    assert!(
        (area(&divided_rows[&split]) + area(&divided_rows[&split_new]) - area(&before[&split]))
            .abs()
            < 1e-6
    );
    assert!(
        divided_rows[&split_new]["nucleus_area_um2"]
            .parse::<f64>()
            .unwrap()
            > 0.
    );
    let polygon = vec![[14., 93.], [22., 93.], [22., 101.], [14., 101.]];
    let drawn: GuidedImaging = client
        .call(edit(
            divided.revision,
            vec![
                CellCorrection::Draw {
                    outline: polygon.clone(),
                    nucleus: Some(vec![[16., 95.], [20., 95.], [20., 99.], [16., 99.]]),
                },
                CellCorrection::ExcludeRegion {
                    outline: vec![[15., 62.], [32., 62.], [32., 80.], [15., 80.]],
                },
            ],
        ))
        .await
        .unwrap();
    let drawn_state = read(&client, &project).await;
    let drawn_id = drawn_state.steps[5].facts["corrections"][&field][2]["result_cells"][0]
        .as_u64()
        .unwrap() as u32;
    let drawn_rows = rows(&drawn_state);
    assert!(area(&drawn_rows[&drawn_id]) > 0.);
    assert!(!drawn_rows[&drawn_id]["nucleus_area_um2"].is_empty());
    let undone: GuidedImaging = client
        .call(Call::UndoImageCellFix {
            project: project.clone(),
            revision: drawn.revision,
        })
        .await
        .unwrap();
    let undone_state = read(&client, &project).await;
    assert_eq!(
        undone_state.steps[5].facts["undone_fixes"][0]["fix"]["kind"],
        "draw"
    );
    assert!(!rows(&undone_state).contains_key(&drawn_id));
    assert_eq!(
        rows(&undone_state)[&(at(24, 70) >> 4)]["excluded"],
        "region"
    );
    assert_ne!(
        drawn_state.steps[4].facts["full"]["fields"],
        undone_state.steps[4].facts["full"]["fields"]
    );
    assert_eq!(
        undone_state.steps[5].facts["patches"],
        new_patches.steps[5].facts["patches"]
    );
    let fixed: GuidedImaging = client
        .call(edit(
            undone.revision,
            vec![
                CellCorrection::Draw {
                    outline: polygon,
                    nucleus: None,
                },
                CellCorrection::Remove {
                    cell: at(24, 26) >> 4,
                },
            ],
        ))
        .await
        .unwrap();
    let fixed_state = read(&client, &project).await;
    let new_draw = fixed_state.steps[5].facts["corrections"][&field][2]["result_cells"][0]
        .as_u64()
        .unwrap() as u32;
    assert_ne!(new_draw, drawn_id);
    assert!(rows(&fixed_state)[&new_draw]["nucleus_area_um2"].is_empty());
    let fix_of_merge: GuidedImaging = client
        .call(edit(
            fixed.revision,
            vec![CellCorrection::Split {
                cell: left,
                line: [[52., 12.], [52., 40.]],
            }],
        ))
        .await
        .unwrap();
    let fix_of_merge_state = read(&client, &project).await;
    let dependent_id = fix_of_merge_state.steps[5].facts["corrections"][&field][4]["result_cells"]
        [1]
    .as_u64()
    .unwrap() as u32;
    let transitive: GuidedImaging = client
        .call(edit(
            fix_of_merge.revision,
            vec![CellCorrection::Remove { cell: dependent_id }],
        ))
        .await
        .unwrap();
    let listed = |revision, index| Call::UndoListedImageCellFix {
        project: project.clone(),
        field: field.clone(),
        revision,
        index,
    };
    assert!(
        client
            .call::<GuidedImaging>(listed(fixed.revision, 0))
            .await
            .is_err()
    );
    let restored: GuidedImaging = client.call(listed(transitive.revision, 0)).await.unwrap();
    let restored_state = read(&client, &project).await;
    let history = restored_state.steps[5].facts["undone_fixes"]
        .as_array()
        .unwrap();
    assert_eq!(history.len(), 4);
    assert_eq!(history[1]["fix"]["kind"], "merge");
    assert_eq!(history[1]["reason"], "selected");
    assert_eq!(history[2]["fix"]["kind"], "split");
    assert_eq!(history[3]["fix"]["kind"], "remove");
    assert!(history[2..].iter().all(
        |row| row["reason"] == "depends_on_undone_fix" && row["revision"] == restored.revision
    ));
    let restored_rows = rows(&restored_state);
    assert!(restored_rows.contains_key(&right));
    assert!(restored_rows.contains_key(&split_new));
    assert!(restored_rows.contains_key(&new_draw));
    assert!(!restored_rows.contains_key(&dependent_id));
    assert_eq!(restored_rows[&(at(24, 70) >> 4)]["excluded"], "region");
    let corrected: ImageFoundCells = client.call(found_table(restored.revision)).await.unwrap();
    assert_ne!(corrected.cells_table, summary.cells_table);
    let fixed: GuidedImaging = client
        .call(edit(
            restored.revision,
            vec![CellCorrection::Merge {
                cells: [left, right],
            }],
        ))
        .await
        .unwrap();
    assert!(
        client
            .call::<GuidedImaging>(Call::UndoImageCellFix {
                project: project.clone(),
                revision: drawn.revision,
            })
            .await
            .is_err()
    );
    let checked: GuidedImaging = client
        .call(Call::ConfirmImageCells {
            project: project.clone(),
            revision: fixed.revision,
            hand_counts: vec![HandCount {
                patch,
                marks: vec![[52., 26.], [108., 70.]],
            }],
        })
        .await
        .unwrap();
    let c = read(&client, &project).await;
    assert_eq!(
        c.steps[5].facts["corrections"][&field]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        c.steps[5].facts["excluded_regions"][&field]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(c.steps[5].facts["hand_score"]["matched"], 2);
    assert_eq!(c.steps[5].facts["hand_score"]["patches"][0]["matched"], 2);
    let thresholds = |groups_hidden| Call::ImageThresholds {
        project: project.clone(),
        revision: checked.revision,
        groups_hidden,
        thresholds: Vec::new(),
    };
    let blinded: Vec<Value> = client.call(thresholds(None)).await.unwrap();
    assert!(blinded.iter().all(|r| r["method"] == "control"
        && r["control_cells"] == 8
        && r["weak"] == true
        && r["groups"].as_object().unwrap().is_empty()));
    assert!(!serde_json::to_string(&blinded).unwrap().contains("Treated"));
    let revealed: Vec<Value> = client.call(thresholds(Some(false))).await.unwrap();
    assert!(revealed[0]["groups"]["Treated"].is_object());
    let thresholds: Vec<CellThreshold> = blinded
        .iter()
        .map(|m| CellThreshold {
            channel: m["channel"].as_u64().unwrap() as u32,
            value: m["suggestion"].as_f64().unwrap(),
            method: CellThresholdMethod::Control,
        })
        .collect();
    let _: ImageTile = client
        .call(outline(Some(thresholds[0].clone())))
        .await
        .unwrap();
    let measured: GuidedImaging = client
        .call(Call::SaveImageThresholds {
            dab_bands: None,
            project: project.clone(),
            revision: checked.revision,
            groups_hidden: true,
            thresholds,
            double_positive: Some(
                serde_json::from_value(serde_json::json!({"channels":[1,2]})).unwrap(),
            ),
        })
        .await
        .unwrap();
    let positive = read(&client, &project).await;
    let methods = positive.steps[6].methods.as_deref().unwrap();
    for line in positive.steps[6].facts["thresholds"].as_array().unwrap() {
        assert!(methods.contains(&format!(
            "{} > {:.2} (control",
            line["marker"].as_str().unwrap(),
            line["value"].as_f64().unwrap()
        )));
    }
    let shares = positive.steps[6].facts["sample_shares"].as_array().unwrap();
    assert_eq!(shares.len(), 6 * 3);
    assert!(shares.iter().all(|r| r["sample"] != "Negative"));
    let table =
        fs::read_to_string(alias.join(positive.steps[6].facts["fields_table"].as_str().unwrap()))
            .unwrap();
    for row in shares {
        let (numerator, denominator) = table
            .lines()
            .skip(1)
            .map(|line| line.split(',').collect::<Vec<_>>())
            .filter(|cols| row["sample"] == cols[1] && row["measure"] == cols[2])
            .fold((0u64, 0u64), |(n, d), cols| {
                (
                    n + cols[3].parse::<u64>().unwrap(),
                    d + cols[4].parse::<u64>().unwrap(),
                )
            });
        assert_eq!(row["numerator"], numerator);
        assert_eq!(row["denominator"], denominator);
        if denominator != 0 {
            assert!(
                (row["share"].as_f64().unwrap() - numerator as f64 / denominator as f64).abs()
                    < 1e-9
            );
        } else {
            assert!(row["share"].is_null());
        }
    }
    let sample_shares = || Call::ReadImageSampleShares {
        project: project.clone(),
        revision: measured.revision,
    };
    let saved: Vec<ImageSampleShare> = client.call(sample_shares()).await.unwrap();
    assert_eq!(
        serde_json::to_value(&saved).unwrap(),
        positive.steps[6].facts["sample_shares"]
    );
    let record_path = alias.join(GUIDED_RECORD);
    let original = fs::read(&record_path).unwrap();
    let mut older: Value = serde_json::from_slice(&original).unwrap();
    older["steps"][6]["facts"]
        .as_object_mut()
        .unwrap()
        .remove("sample_shares");
    fs::write(&record_path, serde_json::to_vec(&older).unwrap()).unwrap();
    let legacy: Vec<ImageSampleShare> = client.call(sample_shares()).await.unwrap();
    fs::write(&record_path, original).unwrap();
    assert_eq!(saved, legacy);
    assert_eq!(
        positive.steps[6].facts["double_positive"]["denominator"],
        "first"
    );
    assert_eq!(
        positive.steps[6].facts["bleed_through"][0]["markers"],
        serde_json::json!(["PCNA", "M2"])
    );
    assert!(
        positive.steps[6].facts["bleed_through"][0]["measures"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("double_positive"))
    );
    assert!(positive.steps[6].facts["quadrants"][3].as_u64().unwrap() > 0);
    assert!(
        Path::new(&project)
            .join(positive.steps[6].facts["cells_table"].as_str().unwrap())
            .is_file()
    );
    assert_eq!(
        positive.steps[6].facts["thresholds"][0]["coded_letters"]
            .as_object()
            .unwrap()
            .len(),
        6
    );
    let planned: Value = client
        .call(Call::PlanImageComparison {
            project: project.clone(),
            revision: measured.revision,
        })
        .await
        .unwrap();
    assert_eq!(
        planned["defaults"],
        serde_json::json!({"adjustment":"holm","min_fields":2,"min_cells":100})
    );
    assert!(
        planned["measures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|measure| measure["id"] == "brightness_1"
                && measure["selected"] == false
                && measure["requires_confirmation"] == true)
    );
    let why = no_comparison();
    let has_r = why.is_none();
    if has_r {
        let run = |revision, comparison| Call::CompareImageGroups {
            project: project.clone(),
            revision,
            comparison,
            allow_scheduler_node: false,
            author: None,
        };
        finished(
            &client,
            client
                .call(run(measured.revision, ImageComparison::default()))
                .await
                .unwrap(),
        )
        .await;
        let compared = read(&client, &project).await;
        assert_eq!(compared.steps[6].facts, positive.steps[6].facts);
        let positive_figures = &compared.steps[6].figures;
        assert_eq!(positive_figures.len(), 3);
        assert_eq!(
            positive_figures
                .iter()
                .filter(|figure| figure.file.contains("-threshold-"))
                .count(),
            2
        );
        assert_eq!(
            positive_figures
                .iter()
                .filter(|figure| figure.file.ends_with("-quadrants.png"))
                .count(),
            1
        );
        assert!(
            positive_figures
                .iter()
                .all(|figure| compared.steps[6].outputs.contains(&figure.file)
                    && alias.join(&figure.file).is_file())
        );
        let tests = compared.steps[8].facts["tests"].as_array().unwrap();
        assert!(tests.iter().any(|r| r["measure"] == "double_positive"
            && r["bleed_through"][0]["markers"] == serde_json::json!(["PCNA", "M2"])));
        assert!(tests.iter().any(|r| r["test"] == "Welch's t-test"));
        assert!(
            tests
                .iter()
                .any(|r| r["measure"] == "positive_1" && r["p_holm"].is_number())
        );
        let comparison_step = &compared.steps[8];
        let measures = comparison_step.facts["selected_measures"]
            .as_array()
            .unwrap();
        assert_eq!(measures.len(), 3);
        assert_eq!(comparison_step.figures.len(), measures.len());
        for measure in measures {
            let suffix = format!("-{}.png", measure.as_str().unwrap());
            assert!(
                comparison_step
                    .figures
                    .iter()
                    .any(|figure| figure.file.ends_with(&suffix))
            );
        }
        assert!(
            comparison_step
                .outputs
                .iter()
                .all(|file| !file.contains("-threshold-") && !file.contains("-quadrants."))
        );
        // Options…' Preview (Q1378): each SuperPlot drawn into the
        // previews' folder, the record and its figures left as they were.
        let previewed: Vec<sandhill_proto::GuidedFigure> = client
            .call(Call::PreviewImageSuperPlots {
                project: project.clone(),
                revision: call(&compared),
                comparison: ImageComparison {
                    figure: Some(sandhill_proto::GroupFigureOptions {
                        bar: "sd".into(),
                        text_size: 15.0,
                        ..Default::default()
                    }),
                    ..ImageComparison::default()
                },
                allow_scheduler_node: false,
            })
            .await
            .unwrap();
        assert_eq!(previewed.len(), comparison_step.figures.len());
        for figure in &previewed {
            assert!(
                figure
                    .file
                    .starts_with(".sandhill/figure-preview/superplot-")
                    && alias.join(&figure.file).is_file(),
                "{figure:?}"
            );
        }
        let unchanged = read(&client, &project).await;
        assert_eq!(unchanged.steps[8], compared.steps[8]);
        assert!(
            unchanged.steps[8]
                .methods
                .as_deref()
                .unwrap()
                .contains("group means and their 95% confidence intervals")
        );
        assert_eq!(call(&unchanged), call(&compared));
        let paired = ImageComparison {
            test: ImageGroupTest::Paired,
            pair_factor: Some("Pair".into()),
            adjustment: ImageMeasureAdjustment::None,
            min_fields: 3,
            min_cells: 17,
            figure: Some(sandhill_proto::GroupFigureOptions {
                bar: "sem".into(),
                marks: "none".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        finished(
            &client,
            client.call(run(call(&compared), paired)).await.unwrap(),
        )
        .await;
        let paired = read(&client, &project).await;
        assert!(
            paired.steps[8]
                .checks
                .iter()
                .any(|check| check.text.contains("fewer than 3 usable fields"))
        );
        assert!(
            paired.steps[8]
                .checks
                .iter()
                .any(|check| check.text.contains("fewer than 17 cells"))
        );
        let result = paired.steps[8].facts["tests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["measure"] == "positive_1" && r["test"] == "Paired t-test")
            .unwrap();
        assert!(result["p_value"].is_number() && result["p_holm"].is_null());
        let sentence = result["sentence"].as_str().unwrap();
        assert!(
            sentence.contains("Treated is ")
                && sentence.contains("percentage points above Control")
                && sentence.contains("95% interval")
                && sentence.contains("p = "),
            "{sentence}"
        );
    }
    if let Some(why) = why {
        skips::part("the group comparisons", why);
    }
    let report = |rev| Call::ReportImageCells {
        project: project.clone(),
        revision: rev,
        fields: Vec::new(),
        allow_scheduler_node: false,
    };
    let before = read(&client, &project).await;
    finished(&client, client.call(report(call(&before))).await.unwrap()).await;
    let after = read(&client, &project).await;
    assert_eq!(after.steps[9].facts["selection"], "group_median");
    assert_eq!(after.steps[9].facts["representative_measure"], "positive_1");
    let report_path = Path::new(&project).join(after.report_file.as_ref().unwrap());
    let text = fs::read_to_string(&report_path).unwrap();
    assert!(text.contains("Pictures for the paper") && text.contains("threshold"));
    assert!(text.contains("PCNA and M2 rose and fell together"));
    assert!(text.contains("removed 1, merged 1, split 1, and drew 1"));
    if has_r {
        assert!(text.contains("percentage points above Control"));
        let positive_plot = after.steps[6]
            .figures
            .iter()
            .find(|figure| figure.file.ends_with("-quadrants.png"))
            .unwrap();
        assert!(text.contains(&positive_plot.file));
        let methods =
            fs::read_to_string(alias.join(after.steps[9].facts["methods_file"].as_str().unwrap()))
                .unwrap();
        assert!(methods.contains("Paired samples were compared with a paired t-test."));
        assert!(methods.contains("P-values were left unadjusted across measures"));
        assert!(methods.contains("below 3 usable fields or 17 cells"));
        assert!(methods.contains("group means and their SEM. No comparison brackets are shown."));
    }
    assert!(after.steps[9].outputs.iter().any(|p| p.ends_with(".tiff")));
    // The saved merge adds the channels' colours, as the picture on screen
    // does (app/src/images/mix.rs), so that it shows where two overlap.
    let adds = r#"
import sys
import numpy as np
from PIL import Image
merge, *channels = sys.argv[1:]
middle = lambda path: (lambda p: p[len(p)//5:len(p)*3//5].astype(float))(np.asarray(Image.open(path)))
colours = [[int(c[i:i+2], 16) for i in (1, 3, 5)] for c in channels[1::2]]
parts = [middle(p)[..., None]/255*c for p, c in zip(channels[::2], colours)]
total = np.minimum(sum(parts), 255)
print(np.abs(middle(merge)-total).max() <= len(parts), (total-np.maximum.reduce(parts)).max() > 20)
"#;
    let saved = after.steps[9].outputs.iter();
    let merge = saved.clone().find(|p| p.ends_with("-merge.png")).unwrap();
    let imaging = after.imaging.as_ref().unwrap();
    let mut asked = vec![Path::new(&project).join(merge).display().to_string()];
    for channel in 0..imaging.fields[0].channels.len() {
        let own = merge.replace("-merge.png", &format!("-channel-{}.png", channel + 1));
        if saved.clone().any(|p| *p == own) {
            asked.push(Path::new(&project).join(own).display().to_string());
            asked.push(imaging.channel_colour(channel));
        }
    }
    let python = common::python().unwrap();
    let out = common::python_command(&python)
        .args(["-c", adds])
        .args(&asked)
        .output();
    let out = String::from_utf8(out.unwrap().stdout).unwrap();
    assert_eq!(out.trim(), "True True", "{asked:?}");
    fs::write(&report_path, "Kept by the researcher").unwrap();
    finished(&client, client.call(report(call(&after))).await.unwrap()).await;
    let again = read(&client, &project).await;
    assert_ne!(after.report_file, again.report_file);
    assert_eq!(
        fs::read_to_string(&report_path).unwrap(),
        "Kept by the researcher"
    );

    let changed: GuidedImaging = client
        .call(Call::SaveImageQuality {
            project: project.clone(),
            revision: call(&again),
            settings_confirmed: true,
            exclude_autofluorescence: true,
        })
        .await
        .unwrap();
    let stale = read(&client, &project).await;
    assert_eq!(stale.steps[6].status, GuidedStatus::OutOfDate);
    assert_eq!(stale.steps[4].status, again.steps[4].status);
    assert_eq!(stale.steps[4].facts, again.steps[4].facts);
    assert!(client.call::<ImageTile>(outline(None)).await.is_ok());
    assert!(
        stale.steps[5].facts["autofluorescence"]["excluded_cells"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        client
            .call::<QuickInstalling>(find(changed.revision, settings.clone(), false, false))
            .await
            .is_err()
    );
    finished(
        &client,
        client
            .call(find(changed.revision, settings, false, true))
            .await
            .unwrap(),
    )
    .await;
    let fluorescent = read(&client, &project).await;
    assert_eq!(
        fluorescent.steps[5].facts["excluded_regions"][&field]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(
        fluorescent.steps[5].facts["corrections"]
            .as_object()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        fluorescent.steps[5].facts["dropped_fixes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        fluorescent.steps[5].facts["dropped_fixes"][0]["fixes"][&field]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    let mut old: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    old["steps"][5]["facts"]["corrections"][&field] = Value::Null;
    fs::write(&record_path, serde_json::to_vec(&old).unwrap()).unwrap();
    let reopened = read(&client, &project).await;
    assert!(reopened.steps[5].facts["corrections"].get(&field).is_none());
    let fixed: GuidedImaging = client
        .call(edit(
            call(&reopened),
            vec![CellCorrection::Remove {
                cell: at(24, 26) >> 4,
            }],
        ))
        .await
        .unwrap();
    let _: GuidedImaging = client.call(listed(fixed.revision, 0)).await.unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(
        saved["steps"][5]["facts"]["corrections"],
        serde_json::json!({})
    );
    let fluorescent = read(&client, &project).await;

    // When the locally pinned model is provided, exercise both device
    // settings using made-up pixels and verify what the record says.
    let models = python
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("share/sandhill-models");
    if models.join("instanseg.pt").is_file() {
        let cpu = FindCellSettings {
            device: CellDevice::Cpu,
            ..Default::default()
        };
        finished(
            &client,
            client
                .call(find(call(&fluorescent), cpu, true, false))
                .await
                .unwrap(),
        )
        .await;
        let trial = read(&client, &project).await;
        assert_eq!(trial.steps[4].facts["trial"]["model"]["version"], "0.1.1");
        assert_eq!(trial.steps[4].facts["trial"]["device"], "cpu");
        if cfg!(target_os = "macos") {
            finished(
                &client,
                client
                    .call(find(call(&trial), FindCellSettings::default(), true, false))
                    .await
                    .unwrap(),
            )
            .await;
            let trial = read(&client, &project).await;
            assert_eq!(trial.steps[4].facts["trial"]["device"], "mps");
        }
    } else {
        skips::part("the InstanSeg trials", "no InstanSeg model");
    }
    if models.join("cpsam_v2").is_file() {
        let ready = read(&client, &project).await;
        let settings = FindCellSettings {
            finder: CellFinder::Cellpose,
            ..Default::default()
        };
        finished(
            &client,
            client
                .call(find(call(&ready), settings, true, false))
                .await
                .unwrap(),
        )
        .await;
        let tried = read(&client, &project).await;
        assert_eq!(tried.steps[4].facts["trial"]["model"]["name"], "cpsam_v2");
    } else {
        skips::part("the Cellpose trial", "no Cellpose model");
    }
}

#[test]
fn imaging_anova_pools_fields_and_adjusts_across_measures() {
    let Some(rscript) = common::test_rscript() else {
        return;
    };
    if !common::r_has(&rscript, &["jsonlite", "ggplot2", "PubOmixR"]) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path();
    let code = [
        sandhill_daemon::quick::run::SCRIPT,
        include_str!("../assets/quick/images/compare.R"),
    ];
    fs::write(root.join("code.R"), code.join("\n")).unwrap();
    // As the daemon runs them: `source` reads the code in one go.
    let driver = r#"
source("code.R", keep.source = FALSE)
request <- jsonlite::fromJSON(commandArgs(TRUE)[[1L]], simplifyVector = FALSE)
result <- sandhill_quick(request)
jsonlite::write_json(result, "answer.json", auto_unbox = TRUE, na = "null", digits = NA)
"#;
    fs::write(root.join("statistics.R"), driver).unwrap();
    let mut field_rows = String::from("field,sample,measure,numerator,denominator,value,cells\n");
    let mut design = Vec::new();
    for sample in 1..=9 {
        let group = ["A", "B", "C"][(sample - 1) / 3];
        design.push(
            serde_json::json!({"sample":format!("S{sample}"),"group":group,"pair":format!("Block-{}",(sample-1)%3),"second":""}),
        );
        for marker in 1..=2 {
            field_rows.push_str(&format!(
                "F{sample}-1,S{sample},positive_{marker},0,10,0,10\n"
            ));
            field_rows.push_str(&format!(
                "F{sample}-2,S{sample},positive_{marker},{},90,{},90\n",
                sample * 10,
                sample as f64 / 9.0
            ));
        }
    }
    fs::write(root.join("fields.csv"), &field_rows).unwrap();
    fs::write(root.join("cells.csv"), "field,sample,role,excluded\n").unwrap();
    fs::create_dir(root.join("plots")).unwrap();
    fs::create_dir(root.join("tables")).unwrap();
    let config = root.join("request.json");
    let answer = || {
        let process = std::process::Command::new(&rscript)
            .current_dir(root)
            .args(["--vanilla", "statistics.R", "request.json"])
            .output()
            .unwrap();
        assert!(
            process.status.success(),
            "{}",
            String::from_utf8_lossy(&process.stderr)
        );
        serde_json::from_slice::<Value>(&fs::read(root.join("answer.json")).unwrap()).unwrap()
    };
    let run = |test: &str, pairs: Value| {
        let payload = serde_json::json!({
            "action":"compare_image_groups","samples":design,
            "comparison":{"test":test, "reference":"A","pairs":pairs},
            "cells":"cells.csv","fields":"fields.csv","plots":"plots","output":"tables",
            "prefix":"trial","labels":{"positive_1":"Marker 1", "positive_2":"Marker 2"}
        });
        fs::write(&config, serde_json::to_vec(&payload).unwrap()).unwrap();
        answer()
    };
    let found = run("automatic", serde_json::json!([]));
    let tests = found["tests"].as_array().unwrap();
    assert_eq!(tests.iter().filter(|r| r["test"] == "Dunnett").count(), 4);
    for row in tests.iter().filter(|r| r["test"] == "One-way ANOVA") {
        assert!((row["p_value"].as_f64().unwrap() - 0.001).abs() < 1.0e-9);
        let sentence = row["sentence"].as_str().unwrap();
        assert!(
            sentence.contains("A mean 20%") && sentence.contains("C mean 80%"),
            "{sentence}"
        );
        assert!(!sentence.contains("ANOVA for"), "{sentence}");
    }
    // Holm's across every comparison of both measures together (Q1147).
    let dunnett: Vec<f64> = tests
        .iter()
        .filter(|r| r["test"] == "Dunnett")
        .map(|r| r["p_value"].as_f64().unwrap())
        .collect();
    let mut order: Vec<usize> = (0..dunnett.len()).collect();
    order.sort_by(|a, b| dunnett[*a].total_cmp(&dunnett[*b]));
    let mut holm = vec![0.0; dunnett.len()];
    let mut running: f64 = 0.0;
    for (rank, &i) in order.iter().enumerate() {
        running = running.max(((dunnett.len() - rank) as f64 * dunnett[i]).min(1.0));
        holm[i] = running;
    }
    for (row, want) in tests.iter().filter(|r| r["test"] == "Dunnett").zip(holm) {
        assert!(
            (row["p_holm"].as_f64().unwrap() - want).abs() < 1.0e-9,
            "{row}"
        );
    }
    let pool = fs::read_to_string(root.join("tables/samples.csv")).unwrap();
    assert!(
        pool.lines()
            .any(|line| line.starts_with("\"S1\",\"A\",\"positive_1\",0.1,"))
    );
    // Every pair asked for runs Tukey's (Q1078), said in the engine's
    // words, in percentage points.
    let tukey = run(
        "automatic",
        serde_json::json!([["A", "B"], ["A", "C"], ["B", "C"]]),
    );
    let tests = tukey["tests"].as_array().unwrap();
    assert_eq!(tests.iter().filter(|r| r["test"] == "Tukey").count(), 6);
    for row in tests
        .iter()
        .filter(|r| r["test"] == "Tukey" && r["comparison"] == "C - A")
    {
        assert!((row["difference"].as_f64().unwrap() - 0.6).abs() < 1.0e-9);
        let sentence = row["sentence"].as_str().unwrap();
        assert!(
            sentence.contains("C is 60 percentage points above A (95% interval "),
            "{sentence}"
        );
    }
    assert!(root.join("plots/trial-positive_1.png").is_file());
    // Saved through Sandhill's plain drawing: no font of its PDF is bold
    // (Juanjose, 2026-12-07).
    let pdf = fs::read(root.join("plots/trial-positive_1.pdf")).unwrap();
    let pdf = String::from_utf8_lossy(&pdf);
    assert!(!pdf.contains("-Bold"), "the PDF uses a bold font");
    // These samples differ in exactly the same way in every block: no p made
    // of rounding, but why there is none, with what R prints of that fit
    // (Juanjose, 2026-12-27).
    let exact = run("blocked", serde_json::json!([]));
    let tests = exact["tests"].as_array().unwrap();
    assert_eq!(tests.len(), 2, "each marker's means alone: {tests:#?}");
    for row in tests {
        assert_eq!(
            (&row["test"], &row["p_value"]),
            (&"No test".into(), &Value::Null)
        );
    }
    for marker in ["Marker 1", "Marker 2"] {
        let said = format!(
            "{marker}: The ANOVA can't be worked out for these values. Every experiment changes in exactly the same way, so there is no scatter to hold a difference against. No p-value or interval was calculated, and no other test was used instead."
        );
        let warnings = exact["warnings"].as_array().unwrap();
        let whole = warnings
            .iter()
            .filter_map(Value::as_str)
            .find(|w| w.starts_with(&said))
            .unwrap_or_else(|| panic!("{warnings:#?}"));
        let r_words = exact["r_words"][whole].as_str().unwrap();
        assert!(r_words.contains("Residual standard error: "), "{r_words}");
    }
    // Two markers of the same numbers with Chinese names: as empty boxes,
    // which they were until 2026-12-29 (Juanjose), they gave the same picture.
    let histogram = serde_json::json!({"edges":[0, 1, 2, 3], "counts":[4, 9, 2]});
    let named = |marker: &str, channel: u8| serde_json::json!({"channel":channel,"label":marker,"histogram":histogram});
    let (vessel, muscle) = ("血管", "肌肉");
    let mut payload: Value = serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();
    for folder in ["zh", "zh-positive", "zh-areas", "zh-tables"] {
        fs::create_dir(root.join(folder)).unwrap();
    }
    for (key, value) in [
        ("plots", "zh".into()),
        ("positive_plots", "zh-positive".into()),
        ("area_plots", "zh-areas".into()),
        ("output", "zh-tables".into()),
        (
            "labels",
            serde_json::json!({"positive_1":vessel, "positive_2":muscle}),
        ),
        (
            "histograms",
            serde_json::json!([named(vessel, 1), named(muscle, 2)]),
        ),
        (
            "area_histograms",
            serde_json::json!([named(vessel, 1), named(muscle, 2)]),
        ),
        (
            "thresholds",
            serde_json::json!([{"channel":1,"value":3},{"channel":2,"value":3}]),
        ),
        (
            "area_thresholds",
            serde_json::json!([{"channel":1,"value":3},{"channel":2,"value":3}]),
        ),
    ] {
        payload[key] = value;
    }
    fs::write(&config, serde_json::to_vec(&payload).unwrap()).unwrap();
    let answer = answer();
    let warnings = answer["warnings"].to_string();
    for pair in [
        "zh/trial-positive_",
        "zh-positive/trial-threshold-",
        "zh-areas/trial-area-threshold-",
    ] {
        let picture = |n: u8| fs::read(root.join(format!("{pair}{n}.png"))).unwrap();
        // A computer without a font for them says so.
        let said = !cfg!(target_os = "macos") && warnings.contains("R finds no font for ");
        assert!(
            picture(1) != picture(2) || said,
            "{pair}: boxes, {warnings}"
        );
    }
    let (as_made, moved) = (",50,90,0.5555555555555556,", ",56,90,0.6222222222222222,");
    assert_eq!(field_rows.matches(as_made).count(), 2);
    fs::write(root.join("fields.csv"), field_rows.replace(as_made, moved)).unwrap();
    let blocked = run("blocked", serde_json::json!([]));
    let tests = blocked["tests"].as_array().unwrap();
    assert!(tests.iter().any(|r| r["test"] == "Blocked ANOVA"));
    assert_eq!(tests.iter().filter(|r| r["test"] == "Dunnett").count(), 4);
}

async fn imaging_fixture(client: &mut Client, fixture: &str, path: &Path) {
    let session = client.start_session("python3", None).await.unwrap().id;
    client.subscribe(&session, None).await.unwrap();
    let argv = serde_json::to_string(&[Path::new("fixture"), path]).unwrap();
    let code = format!("import sys\nsys.argv = {argv}\n{fixture}");
    let started: RunStarted = client
        .call(Call::Execute {
            session: session.clone(),
            code,
            cell: None,
            quiet: false,
            by: None,
            quarto_text: None,
            chunk_lines: None,
        })
        .await
        .unwrap();
    timeout(Duration::from_secs(30), async {
        let mut errors = Vec::new();
        loop {
            let event = client.next_event().await.expect("Python kernel closed");
            if event.run.as_deref() == Some(&started.run) {
                if event.msg_type == "error" {
                    errors.push(event.content.clone());
                }
                if event.msg_type == EVENT_RUN_FINISHED {
                    assert_eq!(event.content["status"], "ok", "{errors:?}");
                    break;
                }
            }
        }
    })
    .await
    .unwrap();
    client.unsubscribe(&session).await.unwrap();
    client.shutdown(&session).await.unwrap();
}

/// The tissue is what the approved drawing says (Juanjose, 2026-12-27, Q1853):
/// the dim tissue between nuclei far apart counts, wide dark holes don't, a
/// vessel's lumen does, and the edge stays where the picture ends.
/// Made pictures with known edges, run through the program itself.
#[test]
fn the_tissue_holds_what_lies_between_nuclei_and_ends_where_the_picture_does() {
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) || !common::python_has(&python, &["scipy"]) {
        return;
    }
    let checks = r#"
import sys, tempfile
from pathlib import Path
__name__ = 'parts'
for part in ('readers', 'cells', 'area_blocks', 'area_quality', 'tissue', 'areas', 'work'):
    exec(Path(sys.argv[1], part+'.py').read_text())
import tifffile
folder = Path(sys.argv[2])
SETTINGS = dict(whole_field=False, smoothing_um=1., tissue_smoothing_um=10., tissue_gap_um=50.,
                min_positive_um2=5., close_gap_um=1., fill_hole_um2=5., min_vessel_um2=20., ring_um=3.,
                covered_fraction=.2)
made, build = [], build_tissue
def build_tissue(field, *rest):
    made.append(field['id'])
    return build(field, *rest)
def told(ok, words):
    if not ok:
        print(words)

def scene(name, height, width, um, apart, left=0, holes=(), rings=(), channels=(0, 1), flip=False, dim=60.,
          tiles=None, stored=np.uint16):
    """DAPI and CD31 of a section on glass; sizes in µm, holes and rings as (y, x, radius)."""
    rng = np.random.default_rng(3)
    y, x = (np.arange(round(n/um))*um + um/2 for n in (height, width))
    y, x = np.meshgrid(y, x, indexing='ij')
    tissue = x >= left
    for cy, cx, r, *_ in (*holes, *rings):
        tissue &= np.hypot(y-cy, x-cx) >= r
    nuclei = np.zeros(tissue.shape, bool)
    for cy in np.arange(8, height, apart):
        for cx in np.arange(left+8, width, apart):
            dy, dx = rng.uniform(-apart/8, apart/8, 2)
            ys, xs = (slice(max(0, int((c-6)/um)), int((c+6)/um)+2) for c in (cy+dy, cx+dx))
            nuclei[ys, xs] |= np.hypot(y[ys, xs]-cy-dy, x[ys, xs]-cx-dx) < 4
    dapi = np.where(tissue, dim, 10.)
    dapi[nuclei & tissue] = 900
    cd31 = np.where(tissue, 30., 10.)
    for cy, cx, r, gap in rings:
        out = np.hypot(y-cy, x-cx)
        cd31[(out >= r) & (out < r+6) & ~((x > cx) & (abs(y-cy) < gap/2))] = 1500
    if tiles:
        # Next to no signal, on glass that is a little brighter in one tile.
        cd31 = np.where(x < width/2, *tiles)
    planes = np.stack([rng.poisson(v) for v in (dapi, cd31)]).astype(stored)
    if planes.dtype.kind == 'f':
        planes /= 1000
    if flip:
        planes, tissue = planes[:, :, ::-1], tissue[:, ::-1]
    path = folder / (name+'.ome.tif')
    tifffile.imwrite(path, planes, tile=(256, 256), metadata={'axes': 'CYX'})
    return tissue, dict(id=name, width=tissue.shape[1], height=tissue.shape[0], slices=1, sharpest=0, sum_first=0,
        sum_count=1, projection='projection', display_only=False, spacing=[um, um], channels=list(channels),
        planes=[dict(path=str(path), series=0, channel=c) for c in (0, 1)], measured={'1': 1}, sample='P01',
        role='sample', group=None, blind='A', regions=[], exclusions=[], correction=None,
        tissue=str(folder / (name+'.tissue.tif')))

def preview(field, **settings):
    out = folder / (field['id']+'-preview')
    out.mkdir(exist_ok=True)
    tissue_preview(dict(field=field, settings=SETTINGS | settings, output=str(out)))
    return tifffile.imread(out / 'tissue.tif') > 0

# Nuclei close together, and far apart in tissue too dim to be above the
# background by itself, on glass; a hole 25 µm wide and one of 101 µm. The
# other channel is not in use.
holes = ((100, 200, 12.6), (150, 400, 50.5))
for name, apart, left, dim in (('dense', 24, 90, 60.), ('sparse', 36, 90, 24.)):
    look = dict(left=left, holes=holes, channels=(0,), dim=dim)
    true, field = scene(name, 300, 1200, 1, apart, **look)
    mask = preview(field)
    beyond = np.count_nonzero(mask[:, :90])/300 - np.count_nonzero(~mask[:, 90:130])/300
    # Here only nuclei mark the edge, and the first lie up to 7 µm inside it.
    told(-8 < beyond < 3, f'{name}: the edge is {beyond:.1f} µm out')
    told(np.mean(mask[true]) > .94, f'{name}: {np.mean(mask[true]):.3f} of the tissue is found')
    y, x = np.mgrid[:300, :1200]+.5
    small, large = (np.mean(mask[np.hypot(y-cy, x-cx) < r]) for cy, cx, r in holes)
    told(small == 1, f'{name}: the small hole is {small:.2f} filled')
    told(large < .25, f'{name}: the tear is {large:.2f} filled')
    # Turned round, the blocks of 1,024 cut the picture in other places.
    turned = preview(scene(name+'-turned', 300, 1200, 1, apart, flip=True, **look)[1])
    told(np.array_equal(turned[:, ::-1], mask), f'{name}: a block of the picture has a tissue of its own')

# Any size of a pixel, a small field, tissue up to the picture's border, and no nuclei channel.
for name, *size, left, channels in (('small pixels', 120, 150, .1, 24, 60, (0, 1)), ('half', 240, 300, .5, 24, 60, (0, 1)),
        ('large pixels', 1200, 1500, 4, 24, 400, (0, 1)), ('small field', 40, 50, .2, 24, 0, (0, 1)),
        ('to the border', 400, 500, 1, 24, 0, (0, 1)), ('no nuclei channel', 240, 400, 1, 24, 90, (1,))):
    true, field = scene(name, *size, left, channels=channels)
    share = np.count_nonzero(preview(field)) / np.count_nonzero(true)
    told(.93 < share < 1.07, f'{name}: the tissue is {share:.3f} of the true one')

# Bare glass a tenth of a grey level brighter in the next tile of a stitched
# slide is no tissue, and pictures of decimal numbers below 1 have theirs.
for name, more in (('tiles', dict(tiles=(.15, .05))), ('decimals', dict(stored=np.float32))):
    true, field = scene(name, 300, 1000, 1, 24, 600, **more)
    mask = preview(field)
    told(np.mean(mask[:, :580]) < .01, f'{name}: {np.mean(mask[:, :580]):.3f} of the glass is tissue')
    told(np.mean(mask[true]) > .97, f'{name}: {np.mean(mask[true]):.3f} of the tissue is found')

# An exclusion stays out, however small. A closed ring of CD31 makes a lumen, a broken one a tear.
at = [(150, 150, 40, 0), (150, 400, 40, 20)]
true, field = scene('vessels', 300, 550, 1, 24, rings=at)
box = [[20, 20], [40, 20], [40, 40], [20, 40]]
field['exclusions'] = [dict(polygons=[dict(rings=[box])])]
line = dict(channel=1, value=600., method='manual')
mask = preview(field)
told(not mask[20:40, 20:40].any() and mask[45:60, 20:40].all(), 'the exclusion is not left out alone')
draft_area_tile(dict(field=field, settings=SETTINGS, channel=1, value=600., x=0, y=0, scale=1, width=550, height=300, output=str(folder/'tile')))
area_suggestions(dict(fields=[field], settings=SETTINGS, markers=[dict(channel=1, label='CD31')], thresholds=[], groups_hidden=True))
sizes = {}
for vessels in (False, True):
    out = folder / f'measured-{vessels}'
    (out / 'check').mkdir(parents=True)
    answer = measure_field(dict(field=field, settings=SETTINGS, output=str(out), checkpoint=str(out/'check'), progress=str(out/'progress.json'),
        thresholds=[line], choices=[dict(channel=1, positive_area=True, vessels=vessels, coverage=None)]))
    sizes[vessels] = answer['fields'][0]['tissue_um2']
    layer = tifffile.imread(out / 'tissue.tif') > 0
    told(sizes[vessels] == np.count_nonzero(layer), 'the table and the tissue drawn differ')
    lumen, tear = (layer[cy-20:cy+20, cx-20:cx+20].mean() for cy, cx, *_ in at)
    told((lumen, tear) == (float(vessels), 0), f'with vessels {vessels}: lumen {lumen}, broken ring {tear}')
told(sizes[False] == np.count_nonzero(mask), 'the preview and the measurement differ')
told(3500 < sizes[True]-sizes[False] < 5100, f'the lumen adds {sizes[True]-sizes[False]} µm²')
told(made.count('vessels') == 1, f'the tissue was found {made.count("vessels")} times')
"#;
    let dir = common::tempdir().unwrap();
    let done = common::python_command(&python)
        .args(["-c", checks])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/quick/images"))
        .arg(dir.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}");
    let wrong = String::from_utf8_lossy(&done.stdout);
    assert_eq!(wrong.trim(), "");
}

#[tokio::test]
async fn automatic_tissue_keeps_the_clear_surround_out_of_preview_and_areas() {
    let Some(python) = common::python_with_ipykernel() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("tissue");
    fs::create_dir(&originals).unwrap();
    let (mut client, _daemon) = daemon(&root, true).await;
    imaging_fixture(
        &mut client,
        r#"
from pathlib import Path
import numpy as np, tifffile
y, x = np.mgrid[:128,:128]
rng = np.random.default_rng(17)
marker = rng.integers(65, 95, size=x.shape, dtype=np.uint16)
coverage = rng.integers(65, 95, size=x.shape, dtype=np.uint16)
marker[24:104,32:96] += 120
coverage[24:104,32:96] += 115
rr = (x-64)**2+(y-64)**2
marker[rr <= 6**2] = 900
coverage[(rr > 6**2) & (rr <= 13**2)] = 850
nuclei = np.full_like(marker, 180)
def write(name, channels):
    tifffile.imwrite(Path(sys.argv[1]) / name, np.stack(channels), tile=(32,32),
                     metadata={'axes':'CYX','PhysicalSizeX':.5,'PhysicalSizeY':.5,
                               'Channel':{'Name':['DAPI','CD31','aSMA']}})
write('Synthetic section.ome.tif', [nuclei, marker, coverage])
signal = np.where(x % 32 < 9, 900, 0).astype(np.uint16)
write('Single CD31.ome.tif', [nuclei, 80+signal, 80+signal//10])
"#,
        &originals,
    )
    .await;
    let (project, guide) = create_and_read(&client, &root, "Tissue edge", &originals, None).await;
    let img = guide.imaging.unwrap();
    let field_id = |prefix: &str| {
        img.fields
            .iter()
            .find(|f| f.name.starts_with(prefix))
            .unwrap()
            .id
            .clone()
    };
    let field = field_id("Synthetic");
    let single = field_id("Single");
    let img: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: img.revision,
            assignments: vec![ImageAssignment {
                field: single.clone(),
                sample: "Stain".into(),
                role: ImageRole::SingleStained,
            }],
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::RandomOrFixed,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let img: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: img.revision,
            markers: [
                ("DAPI", ImageChannelUse::Nuclei),
                ("CD31", ImageChannelUse::Marker),
                ("aSMA", ImageChannelUse::Marker),
            ]
            .into_iter()
            .map(|(name, use_as)| ImageMarker {
                marker: name.into(),
                use_as,
                colour: None,
                source_channels: Default::default(),
            })
            .collect(),
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: img.revision,
            samples: ImageSamples {
                unit: Some(ImageSampleUnit::Person),
                ..img.samples
            },
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: false,
                author: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let img = read(&client, &project).await.imaging.unwrap();
    let guide: GuidedAnalysis = client
        .call(Call::SetImageAreaMarkers {
            project: project.clone(),
            revision: img.revision,
            markers: vec![ImageAreaMarker {
                channel: 1,
                positive_area: true,
                vessels: true,
                coverage: None,
            }],
        })
        .await
        .unwrap();
    let revision = |g: &GuidedAnalysis| g.imaging.as_ref().unwrap().revision;
    let guide: GuidedAnalysis = client
        .call(Call::SaveImageVesselSquares {
            project: project.clone(),
            revision: revision(&guide),
            channel: 1,
            squares: vec![],
        })
        .await
        .unwrap();
    assert_eq!(
        guide.steps[7].facts["vessel_squares"]["1"],
        serde_json::json!([])
    );
    let settings = ImageAreaSettings::default();
    finished(
        &client,
        client
            .call(Call::PrepareImageTissue {
                project: project.clone(),
                revision: revision(&guide),
                settings: settings.clone(),
                fields: vec![],
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let preview = read(&client, &project).await;
    let stats = &preview.steps[7].facts["tissue_preview"]["fields"][&field];
    let tissue_pixels = stats["tissue_pixels"].as_u64().unwrap();
    assert!((5_120..6_900).contains(&tissue_pixels), "{stats}");
    assert_eq!(stats["tissue_um2"], tissue_pixels as f64 * 0.25);
    let tile: ImageTile = client
        .call(Call::ReadImageTissuePreviewTile {
            project: project.clone(),
            revision: revision(&preview),
            field: field.clone(),
            level: 0,
            x: 0,
            y: 0,
        })
        .await
        .unwrap();
    assert_eq!((tile.width, tile.height), (128, 128));
    let pixels = tile_bytes(&tile).await;
    for (i, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
        let (y, x) = (i / 128, i % 128);
        if (28..100).contains(&y) && (36..92).contains(&x) {
            assert_eq!(*pixel, [1, 0, 0, 0], "Interior pixel {i}");
        }
        if !(17..111).contains(&y) || !(25..103).contains(&x) {
            assert_eq!(*pixel, [0, 0, 0, 0], "Surround pixel {i}");
        }
    }

    // A terminal can still be finishing while the analysis exposes its latest revision.
    use std::os::unix::fs::PermissionsExt;
    let draining = root.join("Find cells in microscope images");
    fs::write(&draining, "#!/bin/sh\nexec /bin/sleep 0.8\n").unwrap();
    fs::set_permissions(&draining, fs::Permissions::from_mode(0o700)).unwrap();
    let prior: TerminalInfo = client
        .call(Call::StartJob {
            project: Some(project.clone()),
            cwd: None,
            job: JobSpec {
                path: Some(draining.to_string_lossy().into_owned()),
                command: None,
            },
        })
        .await
        .unwrap();
    assert!(prior.running);
    // Also exercise the short lock handoff from a synchronous analysis save.
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(Path::new(&project).join(".sandhill/images-work.lock"))
        .unwrap();
    lock.lock().unwrap();
    let release = tokio::spawn(async move {
        sleep(Duration::from_millis(1350)).await;
        drop(lock);
    });

    let value = 217.935_890_459_530_53;
    finished(
        &client,
        client
            .call(Call::MeasureImageAreas {
                project: project.clone(),
                revision: revision(&preview),
                groups_hidden: None,
                settings,
                thresholds: vec![CellThreshold {
                    channel: 1,
                    value,
                    method: CellThresholdMethod::Manual,
                }],
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    release.await.unwrap();
    let measured = &guide.steps[7];
    assert!(measured.facts.get("vessel_squares").is_none());
    let stored = measured.facts["thresholds"][0]["value"].as_f64().unwrap();
    assert!((stored - value).abs() < 1e-12);
    let methods = measured.methods.as_deref().unwrap();
    assert!(methods.contains("CD31 = 217.94 (Manual)"), "{methods}");
    assert!(!methods.contains(&value.to_string()), "{methods}");
    let tile: ImageTile = client
        .call(Call::ReadImageAreaOverlay {
            project: project.clone(),
            revision: revision(&guide),
            field: field.clone(),
            layer: ImageAreaLayer::Tissue,
            channel: None,
            level: 0,
            x: 0,
            y: 0,
        })
        .await
        .unwrap();
    assert_eq!(tile_bytes(&tile).await, pixels);
    let table = fs::read_to_string(
        Path::new(&project).join(measured.facts["areas_table"].as_str().unwrap()),
    )
    .unwrap();
    let area: f64 = table
        .lines()
        .nth(1)
        .unwrap()
        .split(',')
        .nth(5)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(area, tissue_pixels as f64 * 0.25);

    finished(
        &client,
        client
            .call(Call::CalibrateImages {
                project: project.clone(),
                revision: revision(&guide),
                settings: ImageCalibration {
                    single_stains: [(single, 1)].into_iter().collect(),
                    ..Default::default()
                },
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let assessed = read(&client, &project).await;
    let pair = &assessed.steps[3].facts["calibration"]["model"]["pairs"][0];
    assert_eq!(pair["channels"], serde_json::json!([1, 2]));
    assert_eq!(pair["suggest_correction"], true);
    assert_eq!(assessed.steps[7].status, measured.status);
    assert_eq!(assessed.steps[7].facts, measured.facts);
}

#[tokio::test]
async fn vessel_hand_count_uses_five_calibrated_blind_squares_and_reports_differences() {
    let Some(python) = common::python_with_ipykernel() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("tissue");
    fs::create_dir(&originals).unwrap();
    let (mut client, _daemon) = daemon(&root, true).await;
    let fixture = r#"
import numpy as np, tifffile
y,x = np.mgrid[:104,:1000]
marker = np.full(x.shape, 20, np.uint16)
coverage = np.full_like(marker, 20)
for start in range(0,1000,200):
    for cx,cy in [(start+25,20),(start+85,65),(start,45),(start+100,0),
                  (start+140,99),(start+199,80)]:
        marker[(x-cx)**2+(y-cy)**2 <= 4**2] = 1000
    for cx,cy in [(start+25,20),(start+140,99)]:
        coverage[(x-cx)**2+(y-cy)**2 <= 7**2] = 1000
pixels = np.stack([np.full_like(marker, 200), marker, coverage])
tifffile.imwrite(sys.argv[1], pixels, tile=(32,32), metadata={'axes':'CYX',
    'PhysicalSizeX':2.5,'PhysicalSizeY':5.,'Channel':{'Name':['DAPI','VE-cadherin AF488','SMA']}})
"#;
    imaging_fixture(
        &mut client,
        fixture,
        &originals.join("Synthetic field.ome.tif"),
    )
    .await;
    let (project, guide) = create_and_read(&client, &root, "Five squares", &originals, None).await;
    let img = guide.imaging.unwrap();
    let field = img.fields[0].id.clone();
    let img: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: img.revision,
            assignments: vec![],
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::RandomOrFixed,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let img: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: img.revision,
            markers: [
                ("DAPI", ImageChannelUse::Nuclei),
                ("VE-cadherin", ImageChannelUse::Marker),
                ("SMA", ImageChannelUse::Marker),
            ]
            .into_iter()
            .map(|(name, use_as)| ImageMarker {
                marker: name.into(),
                use_as,
                colour: None,
                source_channels: Default::default(),
            })
            .collect(),
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: img.revision,
            samples: ImageSamples {
                unit: Some(ImageSampleUnit::Person),
                ..img.samples
            },
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: false,
                author: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let img = read(&client, &project).await.imaging.unwrap();
    let guide: GuidedAnalysis = client
        .call(Call::SetImageAreaMarkers {
            project: project.clone(),
            revision: img.revision,
            markers: vec![ImageAreaMarker {
                channel: 1,
                positive_area: false,
                vessels: true,
                coverage: Some(2),
            }],
        })
        .await
        .unwrap();
    assert_eq!(
        guide.steps[1].facts["suggested_area_markers"][0]["channel"],
        1
    );
    let rev = |g: &GuidedAnalysis| g.imaging.as_ref().unwrap().revision;
    let squares: Vec<_> = (0..5)
        .map(|i| ImageVesselSquare {
            id: format!("square-{}", i + 1),
            field: field.clone(),
            region: None,
            centre: [100. + 200. * f64::from(i), 50.],
        })
        .collect();
    let save = |revision, squares| Call::SaveImageVesselSquares {
        project: project.clone(),
        revision,
        channel: 1,
        squares,
    };
    let mut invalid = squares.clone();
    invalid[0].centre = [20., 50.];
    assert!(
        client
            .call::<Value>(save(rev(&guide), invalid))
            .await
            .is_err()
    );
    let guide: GuidedAnalysis = client
        .call(save(rev(&guide), squares.clone()))
        .await
        .unwrap();
    let read_counts = |revision| Call::ReadImageVesselSquareCounts {
        project: project.clone(),
        revision,
        channel: 1,
    };
    let before = client
        .call::<Value>(read_counts(rev(&guide)))
        .await
        .unwrap_err();
    assert!(before.to_string().contains("Measure vessels"));
    let placed = &guide.steps[7].facts["vessel_squares"]["1"];
    assert_eq!(placed[0]["bounds"], serde_json::json!([0., 0., 200., 100.]));
    assert_eq!(
        placed[4]["bounds"],
        serde_json::json!([800., 0., 1000., 100.])
    );
    let settings = ImageAreaSettings {
        whole_field: true,
        smoothing_um: 0.,
        ..Default::default()
    };
    finished(
        &client,
        client
            .call(Call::PrepareImageTissue {
                project: project.clone(),
                revision: rev(&guide),
                settings: settings.clone(),
                fields: vec![field.clone()],
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let preview = read(&client, &project).await;
    assert_eq!(preview.steps[7].status, GuidedStatus::NotRun);
    assert_eq!(
        preview.steps[7].facts["tissue_preview"]["fields"][&field]["tissue_pixels"],
        104000
    );
    let tile: ImageTile = client
        .call(Call::ReadImageTissuePreviewTile {
            project: project.clone(),
            revision: rev(&preview),
            field: field.clone(),
            level: 0,
            x: 0,
            y: 0,
        })
        .await
        .unwrap();
    assert!(
        tile_bytes(&tile)
            .await
            .as_chunks::<4>()
            .0
            .iter()
            .all(|v| *v == [1, 0, 0, 0])
    );
    let unsaved = |value| Call::ReadImageAreaLineTile {
        project: project.clone(),
        revision: rev(&preview),
        field: field.clone(),
        settings: settings.clone(),
        threshold: CellThreshold {
            channel: 1,
            value,
            method: CellThresholdMethod::Manual,
        },
        level: 0,
        x: 0,
        y: 0,
    };
    let edge: ImageTile = client.call(unsaved(500.)).await.unwrap();
    let edge = tile_bytes(&edge).await;
    assert!(edge.as_chunks::<4>().0.contains(&[1, 0, 0, 0]));
    assert_eq!(edge.as_chunks::<4>().0[20 * 256 + 25], [0, 0, 0, 0]);
    let empty: ImageTile = client.call(unsaved(2000.)).await.unwrap();
    assert!(tile_bytes(&empty).await.iter().all(|v| *v == 0));
    assert!(read(&client, &project).await.steps[7].facts["thresholds"].is_null());
    let guide = preview;
    finished(
        &client,
        client
            .call(Call::MeasureImageAreas {
                project: project.clone(),
                revision: rev(&guide),
                groups_hidden: None,
                settings: ImageAreaSettings {
                    whole_field: true,
                    smoothing_um: 0.,
                    ..Default::default()
                },
                thresholds: (1..=2)
                    .map(|channel| CellThreshold {
                        channel,
                        value: 500.,
                        method: CellThresholdMethod::Manual,
                    })
                    .collect(),
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    assert_eq!(guide.steps[7].facts["vessel_squares"]["1"], *placed);
    assert_eq!(guide.steps[7].status, GuidedStatus::Done);
    assert!(guide.steps[7].facts["vessel_caution"].is_string());
    let scores: Value = client.call(read_counts(rev(&guide))).await.unwrap();
    assert_eq!(scores.as_array().unwrap().len(), 5);
    assert_eq!(scores[0]["square"]["id"], squares[0].id);
    assert_eq!(scores[0]["vessels"], 4, "{scores}");
    assert_eq!(scores[0]["edge_excluded"], 3, "{scores}");
    assert_eq!(scores[0]["covered"], 1, "{scores}");
    assert_eq!(scores[0]["coverage_measured"], 4, "{scores}");
    assert!(guide.steps[7].facts["vessel_hand_counts"].is_null());
    let submit = |revision, counts| Call::ConfirmImageVesselSquares {
        project: project.clone(),
        revision,
        channel: 1,
        counts,
    };
    let counts: Vec<_> = squares
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let x = s.centre[0] - 100.;
            let marks = match i {
                0 => vec![
                    [x + 25., 20.],
                    [x + 85., 65.],
                    [x + 1., 45.],
                    [x + 100., 1.],
                ],
                1 => vec![[x + 25., 20.], [x + 85., 65.]],
                _ => vec![],
            };
            ImageVesselHandCount {
                square: s.id.clone(),
                marks,
            }
        })
        .collect();
    assert!(
        client
            .call::<Value>(submit(rev(&guide), counts[..4].to_vec()))
            .await
            .is_err()
    );
    let guide: GuidedAnalysis = client.call(submit(rev(&guide), counts)).await.unwrap();
    let rows = &guide.steps[7].facts["vessel_hand_counts"]["1"]["squares"];
    assert_eq!(rows[0]["sandhill"], 4, "{rows}");
    assert_eq!(rows[0]["edge_excluded"], 3, "{rows}");
    assert_eq!(rows[0]["within_15_percent"], true);
    assert_eq!(rows[1]["difference_fraction"], 1.5, "{rows}");
    assert_eq!(rows[1]["within_15_percent"], false);
    assert!(rows[2]["difference_fraction"].is_null());
    finished(
        &client,
        client
            .call(Call::ReportImagePaper {
                project: project.clone(),
                revision: rev(&guide),
                fields: vec![field.clone()],
                vessel_channel: Some(1),
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    let figures = &guide.steps[9].figures;
    assert!(
        figures
            .iter()
            .any(|f| f.label.contains("VE-cadherin vessel outlines"))
    );
    assert!(
        guide.steps[9]
            .outputs
            .iter()
            .any(|f| f.ends_with("vessels-2.tiff"))
    );
    assert!(
        guide.steps[9]
            .outputs
            .iter()
            .any(|f| f.ends_with("vessels-2.pdf"))
    );
    let report: GuidedReportWritten = client
        .call(Call::GuidedReport {
            project: project.clone(),
            render: false,
        })
        .await
        .unwrap();
    let qmd = fs::read_to_string(Path::new(&project).join(report.file)).unwrap();
    assert!(
        qmd.contains("Vessel hand counts") && qmd.contains("+150.0%"),
        "{qmd}"
    );
    let search = sandhill_daemon::kernelspecs::Search::from_env();
    let quarto = sandhill_daemon::preview::find_quarto(&search);
    let lacks = std::env::var_os("SANDHILL_TEST_RSCRIPT")
        .map(|r| common::r_lacks(Path::new(&r), &["knitr", "rmarkdown"]));
    let why = match lacks {
        _ if quarto.is_none() => Some(skips::program("Quarto")),
        None => Some(skips::test_r()),
        Some(lacks) => (!lacks.is_empty()).then(|| skips::r_packages(lacks.join(", "))),
    };
    if why.is_none() {
        let html: GuidedReportWritten = client
            .call(Call::GuidedReport {
                project: project.clone(),
                render: true,
            })
            .await
            .unwrap();
        let page = fs::read_to_string(Path::new(&project).join(html.rendered.unwrap())).unwrap();
        assert!(
            page.contains("VE-cadherin vessel outlines") && page.contains("Vessel hand counts")
        );
        let saved = read(&client, &project).await;
        assert!(
            saved.steps[9]
                .outputs
                .iter()
                .any(|f| f.ends_with("vessels-2.tiff"))
        );
        assert_eq!(&saved.steps[9].figures, figures);
    }
    if let Some(why) = why {
        skips::part("the HTML page", why);
    }
    let mut moved = squares;
    moved[0].centre[1] += 2.;
    let changed: GuidedAnalysis = client.call(save(rev(&guide), moved)).await.unwrap();
    assert!(changed.steps[7].facts["vessel_hand_counts"]["1"].is_null());
}

#[tokio::test]
async fn areas_and_vessels_across_tiles_with_regions_controls_and_report() {
    use serde_json::json;

    let Some(python) = common::python_with_ipykernel() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("tissue");
    fs::create_dir(&originals).unwrap();
    let fixture = r#"
from pathlib import Path
import sys
import numpy as np
import tifffile

folder = Path(sys.argv[1])
y, x = np.mgrid[:96,:2080]
radius = np.hypot(x-2048, y-45)
lamp = .52 + .48 * np.exp(-((x-1040)/730)**2-((y-48)/80)**2)
tifffile.imwrite(folder.parent/'bright.ome.tif', (20+lamp*3000).astype(np.uint16), metadata={'axes':'YX'})
tifffile.imwrite(folder.parent/'dark.ome.tif', np.full(x.shape,20,np.uint16), metadata={'axes':'YX'})
for name in ('A_field01', 'B_field01', 'NoPrimary_field01', 'SingleCD31_field01', 'SingleSMA_field01'):
    nuclear = np.full(x.shape, 400.)
    cd31, sma = np.zeros(x.shape), np.zeros(x.shape)
    if name.startswith(('A_', 'B_')):
        cd31[(radius <= 13) & (radius >= 6)] = 2800
        cd31[(x-100)**2 + (y-32)**2 < 7**2] = 2800
        sma[(radius > 13) & (radius <= 17)] = 2400
    if name.startswith('B_'):
        cd31[(x-100)**2+y**2 < 9**2] = 2800
        cd31[(x-100)**2+(y-95)**2 < 9**2] = 2800
    if name.startswith('SingleCD31'):
        cd31[(x % 50 < 17)] = 2500
    if name.startswith('SingleSMA'):
        sma[(x % 50 < 17)] = 2400
    pixels = np.stack([nuclear, 200+cd31, 180+sma+.1*cd31]) * lamp
    path = folder / (name+'.ome.tif')
    tifffile.imwrite(path, pixels.astype(np.uint16), tile=(32,32),
                     compression='deflate', metadata={'axes':'CYX','PhysicalSizeX':1.,'PhysicalSizeY':1.,
                      'Channel':{'Name':['DAPI','CD31','SMA']},
                     'Plane':{'ExposureTime':[.1, .1, .1]}})
    xml = tifffile.tiffcomment(path)
    gain = 2 if name.startswith('B_') else 1
    xml = xml.replace('<LightPath/></Channel>', f'<DetectorSettings ID="Detector:0:0" Gain="{gain}"/><LightPath/></Channel>', 2)
    tifffile.tiffcomment(path, xml)
"#;
    let (mut client, _daemon) = daemon(&root, true).await;
    imaging_fixture(&mut client, fixture, &originals).await;
    let (project, guide) =
        create_and_read(&client, &root, "Areas and vessels", &originals, None).await;
    let img = guide.imaging.unwrap();
    let find = |stem: &str| {
        img.fields
            .iter()
            .find(|f| f.name.starts_with(stem))
            .unwrap()
            .id
            .clone()
    };
    let field = find("A_");
    let field_b = find("B_");
    let single_cd31 = find("SingleCD31");
    let single_sma = find("SingleSMA");
    let assignments = [
        (find("NoPrimary"), ImageRole::NoPrimary),
        (single_cd31.clone(), ImageRole::SingleStained),
        (single_sma.clone(), ImageRole::SingleStained),
    ]
    .into_iter()
    .map(|(field, role)| ImageAssignment {
        field,
        sample: "Control".into(),
        role,
    })
    .collect();
    let img: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: img.revision,
            assignments,
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::RandomOrFixed,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let markers = [
        ("DAPI", ImageChannelUse::Nuclei),
        ("CD31", ImageChannelUse::Marker),
        ("aSMA AF555", ImageChannelUse::Marker),
    ]
    .into_iter()
    .map(|(name, use_as)| ImageMarker {
        marker: name.into(),
        use_as,
        colour: None,
        source_channels: Default::default(),
    })
    .collect();
    let img: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: img.revision,
            markers,
        })
        .await
        .unwrap();
    let guide = read(&client, &project).await;
    let guesses = guide.steps[1].facts["suggested_area_markers"]
        .as_array()
        .unwrap();
    assert!(
        guesses
            .iter()
            .any(|row| row["channel"] == 1 && row["coverage"] == 2),
        "{guesses:?}"
    );
    let mut samples = img.samples.clone();
    samples.group_factor = Some("Group".into());
    samples.unit = Some(ImageSampleUnit::Person);

    for row in &mut samples.rows {
        row.factors
            .insert("Group".into(), format!("Hidden {}", row.sample));
    }
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: img.revision,
            samples,
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: false,
                author: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let revision = |guide: &GuidedAnalysis| guide.imaging.as_ref().unwrap().revision;
    let guide = read(&client, &project).await;
    let guide: GuidedAnalysis = client
        .call(Call::SaveImageSingleStains {
            project: project.clone(),
            revision: revision(&guide),
            single_stains: [(single_cd31.clone(), 1), (single_sma, 2)]
                .into_iter()
                .collect(),
        })
        .await
        .unwrap();
    assert_eq!(guide.steps[2].facts["single_stains"][&single_cd31], 1);
    let settings = ImageCalibration {
        flat_field: true,
        unmix: false,
        single_stains: Default::default(),
        flat_references: [(
            "0".into(),
            ImageFlatReference {
                bright: root.join("bright.ome.tif").display().to_string(),
                dark: root.join("dark.ome.tif").display().to_string(),
            },
        )]
        .into_iter()
        .collect(),
    };
    let calibrate = |revision, unmix| Call::CalibrateImages {
        project: project.clone(),
        revision,
        allow_scheduler_node: false,
        settings: ImageCalibration {
            unmix,
            ..settings.clone()
        },
    };
    finished(
        &client,
        client
            .call(calibrate(revision(&guide), false))
            .await
            .unwrap(),
    )
    .await;
    let uncorrected = read(&client, &project).await;
    let preview = |revision, field| Call::ReadImageBleedPreviewTile {
        project: project.clone(),
        revision,
        field,
        source_channel: 1,
        receiving_channel: 2,
        level: 0,
        x: 0,
        y: 0,
    };
    let tile = |revision| Call::ReadImageCalibrationTile {
        project: project.clone(),
        revision,
        field: single_cd31.clone(),
        layer: ImageLayer::Finding,
        channel: 2,
        level: 0,
        x: 0,
        y: 0,
    };
    assert!(
        client
            .call::<Value>(preview(revision(&uncorrected), field.clone()))
            .await
            .is_err()
    );
    let proposed: ImageTile = client
        .call(preview(revision(&uncorrected), single_cd31.clone()))
        .await
        .unwrap();
    let before: ImageTile = client.call(tile(revision(&uncorrected))).await.unwrap();
    let proposed = tile_values(proposed).await;
    let before = tile_values(before).await;
    assert!(before.iter().zip(&proposed).any(|(b, p)| b - p > 100.0));
    let guide = read(&client, &project).await;
    assert_eq!(revision(&guide), revision(&uncorrected));
    assert_eq!(
        guide.steps[3].facts["calibration"]["settings"]["unmix"],
        false
    );
    finished(
        &client,
        client
            .call(calibrate(revision(&guide), true))
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    let applied: ImageTile = client.call(tile(revision(&guide))).await.unwrap();
    let applied = tile_values(applied).await;
    assert!(
        applied
            .iter()
            .zip(proposed)
            .all(|(a, p)| (a - p).abs() < 1e-8)
    );
    let model = &guide.steps[3].facts["calibration"]["model"];
    assert_eq!(model["pairs"][0]["suggest_correction"], true);
    let fraction = model["pairs"][0]["fraction"].as_f64().unwrap();
    assert!((0.07..0.14).contains(&fraction), "{model}");
    assert!(
        model["flat"]["0"][0][0].as_f64().unwrap() < model["flat"]["0"][7][7].as_f64().unwrap()
    );
    let scatter: Value = client
        .call(Call::ReadImageBleedScatter {
            project: project.clone(),
            revision: revision(&guide),
            source_channel: 1,
            receiving_channel: 2,
            field: Some(single_cd31.clone()),
        })
        .await
        .unwrap();
    assert_eq!(scatter["controls"][0]["field"], single_cd31);
    assert_eq!(scatter["correction_applied"], true);
    let points = scatter["controls"][0]["points"].as_array().unwrap();
    assert!(!points.is_empty() && points.len() <= 256);
    assert!(points.iter().all(|p| p[0].is_number() && p[1].is_number()));
    let corrected: ImageTile = client
        .call(Call::ReadImageCalibrationTile {
            project: project.clone(),
            revision: revision(&guide),
            field: field.clone(),
            layer: ImageLayer::Finding,
            channel: 0,
            level: 0,
            x: 0,
            y: 0,
        })
        .await
        .unwrap();
    let corrected = tile_values(corrected).await;
    assert!((corrected[0] - corrected[40 * 256 + 210]).abs() < 25.0);
    // "Not counted" for every marker is a choice that is kept (vessels
    // only), not taken as nothing chosen.
    let _: GuidedImaging = client
        .call(Call::SetImageCellMarkers {
            project: project.clone(),
            revision: revision(&guide),
            markers: Vec::new(),
        })
        .await
        .unwrap();
    let guide = read(&client, &project).await;
    assert_eq!(guide.steps[1].facts["positive_cells"], json!([]));
    let guide: GuidedAnalysis = client
        .call(Call::SetImageAreaMarkers {
            project: project.clone(),
            revision: revision(&guide),
            markers: vec![ImageAreaMarker {
                channel: 1,
                positive_area: true,
                vessels: true,
                coverage: Some(2),
            }],
        })
        .await
        .unwrap();
    assert_eq!(
        guide.steps[1].facts["area_markers"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let square = |id: &str, x: f64, y: f64, w: f64, exclude| ImageRegion {
        id: id.into(),
        field: field.clone(),
        name: id.into(),
        exclude,
        polygons: vec![ImagePolygon {
            rings: vec![vec![[x, y], [x + w, y], [x + w, y + w], [x, y + w]]],
        }],
    };
    let guide: GuidedAnalysis = client
        .call(Call::SaveImageRegions {
            project: project.clone(),
            revision: revision(&guide),
            regions: vec![
                square("Vessel square", 2028., 25., 40., false),
                ImageRegion {
                    id: "B square".into(),
                    field: field_b.clone(),
                    ..square("Vessel square", 2028., 25., 40., false)
                },
                ImageRegion {
                    id: "A rest".into(),
                    field: field.clone(),
                    name: "Rest".into(),
                    exclude: false,
                    polygons: vec![],
                },
                ImageRegion {
                    id: "B rest".into(),
                    field: field_b.clone(),
                    name: "Rest".into(),
                    exclude: false,
                    polygons: vec![],
                },
                square("Fold", 89., 21., 22., true),
            ],
        })
        .await
        .unwrap();
    let settings = ImageAreaSettings {
        whole_field: true,
        smoothing_um: 0.,
        ..Default::default()
    };
    let plan: Value = client
        .call(Call::PlanImageAreas {
            project: project.clone(),
            revision: revision(&guide),
            groups_hidden: None,
            settings: settings.clone(),
            thresholds: vec![],
        })
        .await
        .unwrap();
    assert_eq!(plan["suggestions"][0]["method"], "control");
    assert_eq!(plan["suggestions"][0]["groups"], json!({}));
    assert!(!plan.to_string().contains("Hidden "));
    let thresholds: Vec<_> = (1..=2)
        .map(|channel| CellThreshold {
            channel,
            value: 800.,
            method: CellThresholdMethod::Manual,
        })
        .collect();
    let area_job = || Call::MeasureImageAreas {
        project: project.clone(),
        revision: revision(&guide),
        groups_hidden: None,
        settings: settings.clone(),
        thresholds: thresholds.clone(),
        allow_scheduler_node: false,
    };
    let stopped_job: QuickInstalling = client.call(area_job()).await.unwrap();
    let progress = || Call::ReadImageAreaProgress {
        project: project.clone(),
    };
    let interrupted = timeout(Duration::from_secs(60), async {
        loop {
            let status: Value = client.call(progress()).await.unwrap();
            if status["phase"] == "joining" {
                client
                    .call::<Value>(Call::StopTerminal {
                        terminal: stopped_job.job.id.clone(),
                    })
                    .await
                    .unwrap();
                break status;
            }
            assert_ne!(
                status["phase"], "done",
                "Measurement finished before it could be stopped."
            );
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    timeout(Duration::from_secs(20), async {
        loop {
            let status: Value = client.call(progress()).await.unwrap();
            if status["phase"] == "stopped" {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert!(interrupted["completed"].as_u64().unwrap() > 0);
    finished(&client, client.call(area_job()).await.unwrap()).await;
    let guide = read(&client, &project).await;
    assert_eq!(guide.steps[6].status, GuidedStatus::NotRun);
    // Bleed-through was corrected in every field before measuring, so the
    // areas carry no bleed-through warning.
    assert!(
        guide.steps[7]
            .checks
            .iter()
            .all(|check| !check.text.contains("bleed-through from")),
        "{:?}",
        guide.steps[7].checks
    );
    let facts = &guide.steps[7].facts;
    assert_eq!(facts["groups_hidden"], true);
    let table = |name: &str| {
        fs::read_to_string(Path::new(&project).join(facts[name].as_str().unwrap())).unwrap()
    };
    assert_eq!(facts["blocks"][&field]["total"], 2);
    assert_eq!(facts["blocks"][&field]["overlap_um"], 64);
    let resumed_field = interrupted["field"].as_str().unwrap();
    assert_eq!(
        facts["blocks"][resumed_field]["resumed"],
        interrupted["completed"]
    );
    let progress: Value = client
        .call(Call::ReadImageAreaProgress {
            project: project.clone(),
        })
        .await
        .unwrap();
    assert_eq!(progress["phase"], "done", "{progress}");
    assert!(progress["peak_memory_bytes"].as_u64().unwrap() > 0);
    let profiles = table("vessels_table");
    assert!(
        profiles
            .lines()
            .any(|line| line.starts_with(&field_b) && line.contains(",bottom,False,")),
        "{profiles}"
    );
    assert!(
        profiles
            .lines()
            .any(|line| line.starts_with(&field_b) && line.contains(",top,True,")),
        "{profiles}"
    );
    let selected: Vec<_> = profiles.lines().filter(|r| r.starts_with(&field)).collect();
    assert_eq!(selected.len(), 2, "{profiles}");
    for row in selected {
        let columns: Vec<_> = row.split(',').collect();
        assert_eq!(columns[10].parse::<f64>().unwrap(), 109., "{row}");
        assert!(columns[13].parse::<f64>().unwrap() > 0.9, "{row}");
    }
    let tile: ImageTile = client
        .call(Call::ReadImageAreaOverlay {
            project: project.clone(),
            revision: revision(&guide),
            field: field.clone(),
            layer: ImageAreaLayer::Vessels,
            channel: Some(1),
            level: 0,
            x: 7,
            y: 0,
        })
        .await
        .unwrap();
    assert_eq!((tile.width, tile.height), (256, 96));
    assert!(
        tile_bytes(&tile)
            .await
            .as_chunks::<4>()
            .0
            .contains(&[1, 0, 0, 0])
    );
    let edge: ImageTile = client
        .call(Call::ReadImageAreaOverlay {
            project: project.clone(),
            revision: revision(&guide),
            field: field_b.clone(),
            layer: ImageAreaLayer::Positive,
            channel: Some(1),
            level: 0,
            x: 8,
            y: 0,
        })
        .await
        .unwrap();
    let edge = tile_bytes(&edge).await;
    assert!(edge.as_chunks::<4>().0.contains(&[1, 0, 0, 0]));
    assert_eq!(&edge[(45 * 32 + 9) * 4..][..4], &[0, 0, 0, 0]);
    let exported: Value = client
        .call(Call::ExportImageQuPath {
            project: project.clone(),
            revision: revision(&guide),
            field: field.clone(),
            include: ImageQuPathExport {
                cells: false,
                regions: false,
                exclusions: false,
                vessels: true,
                cells_as_annotations: false,
            },
        })
        .await
        .unwrap();
    assert_eq!(exported["vessels"], 1);
    assert!(exported["cells_table"].is_null());
    let vessel: Value = serde_json::from_slice(
        &fs::read(Path::new(&project).join(exported["geojson"].as_str().unwrap())).unwrap(),
    )
    .unwrap();
    assert_eq!(
        vessel["features"][0]["properties"]["classification"]["name"],
        "Vessel"
    );
    let plan: Value = client
        .call(Call::PlanImageComparison {
            project: project.clone(),
            revision: revision(&guide),
        })
        .await
        .unwrap();
    assert!(
        plan["measures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == "vessel_density_1")
    );
    assert_eq!(plan["region_groups"]["Rest"].as_object().unwrap().len(), 2);
    assert!(
        plan["measures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["id"] == "vessel_density_1" && row["acquisition_warning"].is_string()),
        "{plan}"
    );
    let why = no_comparison();
    let has_r = why.is_none();
    if has_r {
        finished(
            &client,
            client
                .call(Call::CompareImageGroups {
                    project: project.clone(),
                    revision: revision(&guide),
                    comparison: ImageComparison {
                        region_pairs: vec![["Vessel square".into(), "Rest".into()]],
                        within_regions: vec!["Vessel square".into()],
                        ..Default::default()
                    },
                    allow_scheduler_node: false,
                    author: None,
                })
                .await
                .unwrap(),
        )
        .await;
    }
    if let Some(why) = why {
        skips::part("the comparison of areas", why);
    }
    let guide = read(&client, &project).await;
    if has_r {
        let methods = guide.steps[8].methods.as_deref().unwrap();
        assert!(methods.contains("Samples below 2 usable fields"));
        assert!(methods.contains("vessel density pooled pixel areas"));
        assert!(!methods.contains("cells"), "{methods}");
        let facts = &guide.steps[8].facts;
        assert!(
            facts["tests"]
                .as_array()
                .unwrap()
                .iter()
                .any(|test| test["source_measure"] == "vessel_density_1"
                    && test["label"].as_str().unwrap().contains("within samples")
                    && test["acquisition_warning"].is_string()),
            "{facts}"
        );
        let csv = fs::read_to_string(
            Path::new(&project).join(facts["comparisons_table"].as_str().unwrap()),
        )
        .unwrap();
        assert!(csv.contains("acquisition_warning") && csv.contains("detector gain"));
    }
    finished(
        &client,
        client
            .call(Call::ReportImageCells {
                project: project.clone(),
                revision: revision(&guide),
                fields: vec![field],
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    let report =
        fs::read_to_string(Path::new(&project).join(guide.report_file.as_ref().unwrap())).unwrap();
    assert!(report.contains("Vessels closed gaps") && report.contains("Single-stained controls"));
    assert!(!report.contains("pooled cells"), "{report}");
    assert!(!report.contains("100 cells"), "{report}");
    // The gain warning comes with the comparison's tests, made in R.
    if has_r {
        assert!(report.contains("detector gain"));
    }

    // A new reading with the same correction keeps the numbers and report current.
    finished(
        &client,
        client
            .call(calibrate(revision(&guide), true))
            .await
            .unwrap(),
    )
    .await;
    let assessed = read(&client, &project).await;
    for step in [7, 8, 9] {
        assert_eq!(assessed.steps[step].status, guide.steps[step].status);
        assert_eq!(assessed.steps[step].facts, guide.steps[step].facts);
    }
    assert_eq!(assessed.report_file, guide.report_file);

    // Removing the active unmixing changes the pixels, so results become stale.
    finished(
        &client,
        client
            .call(calibrate(revision(&assessed), false))
            .await
            .unwrap(),
    )
    .await;
    let changed = read(&client, &project).await;
    assert_eq!(changed.steps[7].status, GuidedStatus::OutOfDate);
    assert_eq!(changed.steps[9].status, GuidedStatus::OutOfDate);
    if has_r {
        assert_eq!(changed.steps[8].status, GuidedStatus::OutOfDate);
    }
}

#[tokio::test]
async fn untiled_display_pyramid_and_native_tiff_subifd() {
    let Some(python) = common::python_with_ipykernel() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("originals");
    fs::create_dir(&originals).unwrap();
    let fixture = r#"
from pathlib import Path
import sys
import numpy as np
import tifffile
root = Path(sys.argv[1])
data = np.arange(48*4098, dtype=np.uint16).reshape(48,4098)
pixels = np.stack([data, data//2])
metadata = {'axes':'CYX','PhysicalSizeX':1.,'PhysicalSizeY':1.,'Channel':{'Name':['DAPI','CD31']}}
tifffile.imwrite(root/'untiled.ome.tif', pixels, metadata=metadata)
with tifffile.TiffWriter(root/'native.ome.tif', ome=True) as tif:
    tif.write(pixels, metadata=metadata, tile=(32,32), subifds=1)
    tif.write((pixels[:,::2,::2]+1).astype('uint16'), tile=(32,32), subfiletype=1)
"#;
    let (mut client, _daemon) = daemon(&root, true).await;
    imaging_fixture(&mut client, fixture, &originals).await;
    let (project, guide) = create_and_read(&client, &root, "Pyramids", &originals, None).await;
    let img = guide.imaging.unwrap();
    let untiled = img
        .fields
        .iter()
        .find(|f| f.name.starts_with("untiled"))
        .unwrap();
    let native = img
        .fields
        .iter()
        .find(|f| f.name.starts_with("native"))
        .unwrap();
    assert!(guide.steps[0].facts["display_pyramids"][&untiled.id].is_null());
    let source = |field: &ImageField| ImageSource::Analysis {
        project: project.clone(),
        field: field.id.clone(),
    };
    let plan: Value = client
        .call(Call::PlanImageDisplayPyramid {
            source: source(untiled),
            channel: 0,
        })
        .await
        .unwrap();
    assert_eq!(plan["space"]["required_bytes"], plan["estimate"]["bytes"]);
    assert!(plan["space"]["reserve_bytes"].as_u64().unwrap() > 0);
    assert_eq!(plan["space"]["can_prepare"], true);
    assert_eq!(plan["requires_approval"], true);
    assert!(plan["actual"].is_null() && plan["estimate"]["bytes"].as_u64().unwrap() > 390_000);
    assert!(
        client
            .call::<Value>(Call::PrepareImageDisplayPyramid {
                source: source(untiled),
                channel: 0,
                approved: false
            })
            .await
            .is_err()
    );
    let prepared: Value = client
        .call(Call::PrepareImageDisplayPyramid {
            source: source(untiled),
            channel: 0,
            approved: true,
        })
        .await
        .unwrap();
    let info = &prepared["actual"];
    assert!(info["bytes"].as_u64().unwrap() > 390_000, "{info}");
    assert!(info["seconds"].as_f64().unwrap() > 0.);
    let plan: Value = client
        .call(Call::PlanImageDisplayPyramid {
            source: source(native),
            channel: 0,
        })
        .await
        .unwrap();
    assert_eq!(plan["needs_copy"], false);
    for (f, expected) in [(native, 513.), (untiled, 512.)] {
        let tile: ImageTile = client
            .call(Call::ReadImageTile {
                source: ImageSource::Analysis {
                    project: project.clone(),
                    field: f.id.clone(),
                },
                layer: ImageLayer::Finding,
                channel: 0,
                level: 1,
                x: 1,
                y: 0,
            })
            .await
            .unwrap();
        assert_eq!(tile_values(tile).await[0], expected);
    }
    finished(
        &client,
        client
            .call(Call::ReadImages {
                project: project.clone(),
                allow_scheduler_node: false,
                channel_endings: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let cached: Value = client
        .call(Call::PlanImageDisplayPyramid {
            source: source(untiled),
            channel: 0,
        })
        .await
        .unwrap();
    assert_eq!(cached["actual"], *info);
    let unused: Value = client
        .call(Call::PlanImageDisplayPyramid {
            source: source(untiled),
            channel: 1,
        })
        .await
        .unwrap();
    assert!(unused["actual"].is_null());
    let state = read(&client, &project).await.imaging.unwrap();
    let state: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: state.revision,
            assignments: vec![],
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::RandomOrFixed,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let state: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: state.revision,
            markers: [
                ("DAPI", ImageChannelUse::Nuclei),
                ("CD31", ImageChannelUse::Marker),
            ]
            .into_iter()
            .map(|(name, use_as)| ImageMarker {
                marker: name.into(),
                use_as,
                colour: None,
                source_channels: Default::default(),
            })
            .collect(),
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: state.revision,
            samples: ImageSamples {
                unit: Some(ImageSampleUnit::Person),
                ..state.samples
            },
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: false,
                author: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    let blocks = &guide.steps[3].facts["stitched_blocks"][&native.id];
    assert_eq!(blocks.as_array().unwrap().len(), 3);
    assert!(blocks[0]["focus"].is_number());
}

#[tokio::test]
async fn qupath_regions_and_cells_keep_full_resolution_coordinates_and_table_ids() {
    use serde_json::json;

    let Some(python) = common::python_with_ipykernel() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let originals = root.join("originals");
    fs::create_dir(&originals).unwrap();
    let (mut client, _daemon) = daemon(&root, true).await;
    let fixture = r#"
import numpy as np, tifffile, sys
tifffile.imwrite(sys.argv[1], np.full((2,40,40), 100, dtype=np.uint16),
    metadata={'axes':'CYX','PhysicalSizeX':0.5,'PhysicalSizeY':0.5,'Channel':{'Name':['DAPI','CD31']}})
"#;
    let first = originals.join("Field_field01.ome.tif");
    imaging_fixture(&mut client, fixture, &first).await;
    fs::copy(first, originals.join("Other_field01.ome.tif")).unwrap();
    let (project, guide) =
        create_and_read(&client, &root, "QuPath exchange", &originals, None).await;
    let state = guide.imaging.unwrap();
    let state: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: state.revision,
            assignments: vec![],
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::RandomOrFixed,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let state: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: state.revision,
            markers: [
                ("DAPI", ImageChannelUse::Nuclei),
                ("CD31", ImageChannelUse::Marker),
            ]
            .into_iter()
            .map(|(name, use_as)| ImageMarker {
                marker: name.into(),
                use_as,
                colour: None,
                source_channels: Default::default(),
            })
            .collect(),
        })
        .await
        .unwrap();
    let state: GuidedImaging = client
        .call(Call::SetImageCellMarkers {
            project: project.clone(),
            revision: state.revision,
            markers: vec![CellMarkerUse {
                channel: 1,
                compartment: CellCompartment::WholeCell,
            }],
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: state.revision,
            samples: ImageSamples {
                unit: Some(ImageSampleUnit::Person),
                ..state.samples
            },
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                project: project.clone(),
                allow_scheduler_node: false,
                author: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let state = read(&client, &project).await.imaging.unwrap();
    let field = state.fields[0].id.clone();
    let other = state.fields[1].id.clone();
    let other_name = state.fields[1].name.clone();
    let field_name = state.fields[0].name.clone();

    let cell = json!({
        "type":"Feature","id":"18dcc11b-6a16-4086-9d97-ad26a28328c9",
        "geometry":{"type":"Polygon","coordinates":[[[4.125,4.5],[11.75,4.5],[11.75,11.],[4.125,11.],[4.125,4.5]]]},
        "nucleusGeometry":{"type":"Polygon","coordinates":[[[5.,5.],[7.,5.],[7.,7.],[5.,7.],[5.,5.]]]},
        "properties":{"objectType":"cell","classification":{"names":["CD31","Positive"],"color":[22,77,11]},
                      "measurements":{"Cell: Area µm^2":19.4,"Missing":"NaN"}}
    });
    let region = json!({
        "type":"Feature","id":"9b795a87-ff43-4d9e-b305-c04d77c71b01",
        "geometry":{"type":"Polygon","coordinates":[
            [[3.,3.],[28.,3.],[28.,24.],[3.,24.],[3.,3.]], [[15.,7.],[15.,12.],[20.,12.],[20.,7.],[15.,7.]]
        ]},
        "properties":{"objectType":"annotation","name":"Tissue with hole","classification":{"name":"Tumor"}}
    });
    let geojson = root.join("Field_field01.ome.geojson");
    fs::write(
        &geojson,
        serde_json::to_vec(&json!({"type":"FeatureCollection","features":[cell,region]})).unwrap(),
    )
    .unwrap();
    let table = root.join("measurements.tsv");
    fs::write(&table, "Image\tObject ID\tChannel mean\nFirst\t18dcc11b-6a16-4086-9d97-ad26a28328c9\t150.25\nOther\t10ccf1d9-c000-407b-8953-72561f520c03\t89\n").unwrap();
    let preview: Value = client
        .call(Call::PlanImageQuPathImport {
            project: project.clone(),
            revision: state.revision,
            field: String::new(),
            geojson: geojson.display().to_string(),
            measurements: Some(table.display().to_string()),
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap();
    assert_eq!(preview["field"], field);
    assert_eq!(preview["classes"]["Tumor"]["annotations"], 1);
    assert_eq!(preview["classes"]["CD31: Positive"]["cells"], 1);
    assert_eq!(
        read(&client, &project).await.imaging.unwrap().revision,
        state.revision
    );
    let imported: Value = client
        .call(Call::ImportImageQuPath {
            project: project.clone(),
            revision: state.revision,
            field: String::new(),
            geojson: geojson.to_str().unwrap().into(),
            measurements: Some(table.to_str().unwrap().into()),
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap();
    assert_eq!(imported["field"], field);
    assert_eq!(imported["import"]["cells"], 1);
    assert_eq!(imported["import"]["joined"], 1);
    let revision = imported["revision"].as_u64().unwrap();
    let error = client
        .call::<Value>(Call::PlanImageQuPathImport {
            project: project.clone(),
            revision,
            field: other,
            geojson: geojson.display().to_string(),
            measurements: None,
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(&field_name)
            && error.contains(&other_name)
            && error.contains(cell["id"].as_str().unwrap()),
        "{error}"
    );
    let parent = Path::new(&project).join("QuPath output");
    fs::create_dir(&parent).unwrap();
    let options = ImageQuPathExport {
        cells: false,
        ..Default::default()
    };
    let plan: Value = client
        .call(Call::PlanImageQuPathExport {
            project: project.clone(),
            revision,
            fields: vec![field.clone()],
            include: options.clone(),
            into: Some("QuPath output".into()),
        })
        .await
        .unwrap();
    assert_eq!(plan["geojson_files"], 1);
    assert_eq!(plan["regions"], 1);
    assert_eq!(plan["writes_cells_table"], false);
    assert_eq!(plan["into"], "QuPath output");
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 0);
    let regions_only: Value = client
        .call(Call::ExportImageQuPathInto {
            project: project.clone(),
            revision,
            fields: vec![field.clone()],
            include: options,
            into: parent.display().to_string(),
        })
        .await
        .unwrap();
    assert!(regions_only["cells_table"].is_null());
    assert!(regions_only["fields"][&field]["cells_table"].is_null());
    let output = Path::new(&project).join(regions_only["into"].as_str().unwrap());
    assert!(output.starts_with(&parent));
    assert!(!output.join("cells.csv").exists());
    let guide = read(&client, &project).await;
    assert_eq!(
        guide.steps[7].facts["regions"][0]["polygons"][0]["rings"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(guide.steps[3].facts["regions"][0]["name"], "Tumour");
    let fix = &guide.steps[3].facts["qupath_region_fixes"][0];
    assert_eq!(fix["source"], "in QuPath");
    let exported: Value = client
        .call(Call::ExportImageQuPath {
            project: project.clone(),
            revision: imported["revision"].as_u64().unwrap(),
            field: field.clone(),
            include: Default::default(),
        })
        .await
        .unwrap();
    let result: Value = serde_json::from_slice(
        &fs::read(Path::new(&project).join(exported["geojson"].as_str().unwrap())).unwrap(),
    )
    .unwrap();
    assert_eq!(result["features"][1], cell);
    assert_eq!(result["features"][0]["geometry"], region["geometry"]);
    // Sandhill keeps the region name and QuPath classification separately.
    assert_eq!(
        result["features"][0]["properties"]["classification"]["name"],
        "Tumor"
    );
    let table =
        fs::read_to_string(Path::new(&project).join(exported["measurements"].as_str().unwrap()))
            .unwrap();
    assert!(table.contains("150.25") && !table.contains("72561f520c03"));
    assert!(
        Path::new(&project)
            .join(exported["cells_table"].as_str().unwrap())
            .is_file()
    );
    let undone: GuidedAnalysis = client
        .call(Call::UndoImageQuPathRegion {
            project: project.clone(),
            revision: guide.imaging.as_ref().unwrap().revision,
            fix: fix["id"].as_str().unwrap().into(),
        })
        .await
        .unwrap();
    assert_eq!(undone.steps[3].facts["regions"], json!([]));
    let imported: Value = client
        .call(Call::ImportImageQuPath {
            project: project.clone(),
            revision: undone.imaging.unwrap().revision,
            field: field.clone(),
            geojson: geojson.display().to_string(),
            measurements: None,
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap();
    let state: GuidedImaging = client
        .call(Call::ApplyImageQuPath {
            project: project.clone(),
            revision: imported["revision"].as_u64().unwrap(),
            field: field.clone(),
            use_detections: true,
            complete: false,
            settings: FindCellSettings::default(),
        })
        .await
        .unwrap();
    let checked = read(&client, &project).await;
    assert_eq!(
        checked.steps[5].facts["corrections"][&field][0]["source"],
        "in QuPath"
    );
    let reexport: Value = client
        .call(Call::ExportImageQuPath {
            project: project.clone(),
            revision: state.revision,
            field: field.clone(),
            include: Default::default(),
        })
        .await
        .unwrap();
    let file = |key: &str| Path::new(&project).join(reexport[key].as_str().unwrap());
    let live: Value = serde_json::from_slice(&fs::read(file("geojson")).unwrap()).unwrap();
    assert_eq!(live["features"][1]["id"], cell["id"]);
    assert_eq!(live["features"][1]["geometry"], cell["geometry"]);
    assert_eq!(
        live["features"][1]["nucleusGeometry"],
        cell["nucleusGeometry"]
    );
    let batch: Value = client
        .call(Call::ExportImageQuPathFields {
            project: project.clone(),
            revision: state.revision,
            fields: vec![field.clone()],
            include: ImageQuPathExport {
                cells_as_annotations: true,
                ..Default::default()
            },
        })
        .await
        .unwrap();
    assert_eq!(batch["cells"], 1);
    assert!(
        fs::read_to_string(Path::new(&project).join(batch["cells_table"].as_str().unwrap()))
            .unwrap()
            .contains(cell["id"].as_str().unwrap())
    );
    let annotation: Value = serde_json::from_slice(
        &fs::read(Path::new(&project).join(batch["fields"][&field]["geojson"].as_str().unwrap()))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        annotation["features"][1]["properties"]["objectType"],
        "annotation"
    );
    let state: GuidedImaging = client
        .call(Call::ConfirmImageCells {
            project: project.clone(),
            revision: state.revision,
            hand_counts: vec![],
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageThresholds {
            dab_bands: None,
            project: project.clone(),
            revision: state.revision,
            groups_hidden: true,
            thresholds: vec![CellThreshold {
                channel: 1,
                value: 0.,
                method: CellThresholdMethod::Manual,
            }],
            double_positive: None,
        })
        .await
        .unwrap();
    let measured = read(&client, &project).await;
    assert_eq!(
        measured.steps[6].facts["qupath_agreement"]["disagreement"],
        1.0
    );
    let csv = fs::read_to_string(
        Path::new(&project).join(measured.steps[6].facts["cells_table"].as_str().unwrap()),
    )
    .unwrap();
    assert!(
        csv.contains("QuPath: Cell: Area µm^2")
            && csv.contains("Tumour")
            && csv.lines().count() == 3,
        "{csv}"
    );
    assert_eq!(
        measured.steps[6].facts["qupath_agreement"]["numeric"]["Cell: Area µm^2"]["compared"],
        1
    );
    let write_objects = |features: Vec<Value>| {
        fs::write(
            &geojson,
            serde_json::to_vec(&json!({"type":"FeatureCollection","features":features})).unwrap(),
        )
        .unwrap();
    };
    let mut left = cell.clone();
    left["geometry"]["coordinates"] = json!([[
        [4.125, 4.5],
        [8., 4.5],
        [8., 11.],
        [4.125, 11.],
        [4.125, 4.5]
    ]]);
    let mut right = cell.clone();
    right["id"] = json!("74b8ef4e-e296-4b7b-93c0-0f783202fd97");
    right["geometry"]["coordinates"] =
        json!([[[8., 4.5], [11.75, 4.5], [11.75, 11.], [8., 11.], [8., 4.5]]]);
    right.as_object_mut().unwrap().remove("nucleusGeometry");
    write_objects(vec![left, right]);
    let imported: Value = client
        .call(Call::ImportImageQuPath {
            project: project.clone(),
            revision: measured.imaging.as_ref().unwrap().revision,
            field: field.clone(),
            geojson: geojson.display().to_string(),
            measurements: None,
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap();
    let state: GuidedImaging = client
        .call(Call::ApplyImageQuPath {
            project: project.clone(),
            revision: imported["revision"].as_u64().unwrap(),
            field: field.clone(),
            use_detections: false,
            complete: true,
            settings: FindCellSettings::default(),
        })
        .await
        .unwrap();
    let split = read(&client, &project).await;
    assert_eq!(
        split.steps[5].facts["corrections"][&field][1]["change"],
        "split"
    );
    let restored: GuidedImaging = client
        .call(Call::UndoListedImageCellFix {
            project: project.clone(),
            revision: state.revision,
            field: field.clone(),
            index: 1,
        })
        .await
        .unwrap();
    let result: Value = client
        .call(Call::ExportImageQuPath {
            project: project.clone(),
            revision: restored.revision,
            field: field.clone(),
            include: Default::default(),
        })
        .await
        .unwrap();
    assert_eq!(result["cells"], 1);
    let state: GuidedImaging = client
        .call(Call::ConfirmImageCells {
            project: project.clone(),
            revision: restored.revision,
            hand_counts: vec![],
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageThresholds {
            dab_bands: None,
            project: project.clone(),
            revision: state.revision,
            groups_hidden: true,
            thresholds: vec![CellThreshold {
                channel: 1,
                value: 0.,
                method: CellThresholdMethod::Manual,
            }],
            double_positive: None,
        })
        .await
        .unwrap();
    let measured = read(&client, &project).await;
    finished(
        &client,
        client
            .call(Call::CalibrateImages {
                project: project.clone(),
                revision: measured.imaging.as_ref().unwrap().revision,
                settings: ImageCalibration {
                    flat_field: true,
                    ..Default::default()
                },
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let calibrated = read(&client, &project).await;
    assert_eq!(
        calibrated.steps[5].facts["corrections"],
        measured.steps[5].facts["corrections"]
    );
    assert_eq!(calibrated.steps[6].status, GuidedStatus::OutOfDate);
    let _: GuidedImaging = client
        .call(Call::UndoListedImageCellFix {
            project: project.clone(),
            revision: calibrated.imaging.unwrap().revision,
            field: field.clone(),
            index: 0,
        })
        .await
        .unwrap();
    let undone = read(&client, &project).await;
    assert!(undone.steps[5].facts["corrections"][&field].is_null());
}

#[tokio::test]
async fn separate_bioformats_and_nvidia_reviews_and_optional_java_reader() {
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let (client, _daemon) = daemon(&root, true).await;
    let review: Value = client
        .call(Call::PlanImagingAddon {
            addon: ImagingAddon::Nvidia,
        })
        .await
        .unwrap();
    assert!(
        review["nvidia"]["cuda"].is_string() && review["nvidia"]["cudnn"].is_string(),
        "{review}"
    );
    assert!(review["nvidia"]["cards"].is_array());
    let nvidia: ImagingCellToolsReview = client
        .call(Call::PlanImagingAddon {
            addon: ImagingAddon::Nvidia,
        })
        .await
        .unwrap();
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert_eq!(
            nvidia.imaging.tools.plan.state,
            ReadsToolsState::Unsupported
        );
        assert!(nvidia.imaging.tools.review.is_none());
    } else {
        assert!(
            nvidia.imaging.licences.contains_key("CUDA")
                && nvidia.imaging.licences.contains_key("cuDNN")
        );
        assert!(nvidia.imaging.measurement.as_ref().unwrap().download_bytes > 4_000_000_000);
    }
    let bio: ImagingCellToolsReview = client
        .call(Call::PlanImagingAddon {
            addon: ImagingAddon::BioFormats,
        })
        .await
        .unwrap();
    if bio.imaging.tools.plan.state == ReadsToolsState::Unsupported {
        skips::part("Bio-Formats", "no sandhill-imaging for this platform");
        return;
    }
    assert!(bio.imaging.licences["Bio-Formats"].starts_with("GPL-2.0-or-later"));
    assert!(bio.imaging.measurement.as_ref().unwrap().download_bytes > 234_000_000);
    if std::env::var_os("SANDHILL_TEST_BIOFORMATS_INSTALL").is_none() {
        skips::part(
            "the install",
            skips::asked(
                "downloads of packages run",
                "SANDHILL_TEST_BIOFORMATS_INSTALL",
            ),
        );
        return;
    }
    let Some(python) = common::python() else {
        return;
    };
    if !readers(&python) {
        return;
    }
    let review = bio
        .imaging
        .tools
        .review
        .expect("space and a review token for Bio-Formats");
    finished_by(
        &client,
        client.call(Call::RunImagingTools { review }).await.unwrap(),
        0,
        Duration::from_secs(240),
    )
    .await;
    let file = root.join("Fluorescence reader fallback.vsi");
    let output = common::python_command(&python)
        .args([
            "-c",
            r#"
import io,sys
from pathlib import Path
import numpy as np,tifffile
stack=io.BytesIO()
tifffile.imwrite(stack,np.arange(32*48,dtype=np.uint16).reshape(32,48),
    resolution=(10000/.75,20000),resolutionunit='CENTIMETER',metadata=None)
Path(sys.argv[1]).write_bytes(stack.getvalue())
"#,
        ])
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let source = ImageSource::File {
        path: file.to_str().unwrap().into(),
        series: 0,
    };
    let open: ImageOpen = client
        .call(Call::OpenImage {
            source: source.clone(),
        })
        .await
        .unwrap();
    let ImageOpen::Ready { fields, .. } = open else {
        panic!("{open:?}");
    };
    assert_eq!(fields[0].planes[0].reader_version, "Bio-Formats 8.5.0");
    assert_eq!((fields[0].width, fields[0].height), (48, 32));
    let pixels: Vec<f64> = client
        .call(Call::ReadImagePixel {
            source,
            layer: ImageLayer::Finding,
            x: 4,
            y: 20,
        })
        .await
        .unwrap();
    assert_eq!(pixels, [964.]);
}

/// Point this at the RGB fields from the public human DeepLIIF test set.
/// Leave the originals alone. Use only the isolated imaging test interpreter.
#[tokio::test]
async fn brightfield_donor_counts_and_grades() {
    let Some(input) = std::env::var_os("SANDHILL_TEST_HUMAN_DAB") else {
        skips::test(skips::asked(
            "public human DAB photos",
            "SANDHILL_TEST_HUMAN_DAB",
        ));
        return;
    };
    let Some(_) = common::python() else { return };
    let dir = common::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let photos = root.join("photos");
    fs::create_dir(&photos).unwrap();
    for entry in fs::read_dir(input).unwrap() {
        let file = entry.unwrap();
        if file.file_type().unwrap().is_file() {
            fs::copy(file.path(), photos.join(file.file_name())).unwrap();
        }
    }
    let (client, _daemon) = daemon(&root, true).await;
    let project: String = client
        .call(Call::GuidedCreate {
            kind: GuidedKind::Brightfield,
            language: GuidedLanguage::R,
            parent: root.to_str().unwrap().into(),
            name: "Brightfield".into(),
            inputs: vec![photos.to_str().unwrap().into()],
            sheet: None,
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::ReadImages {
                project: project.clone(),
                allow_scheduler_node: false,
                channel_endings: None,
            })
            .await
            .unwrap(),
    )
    .await;
    let guide = read(&client, &project).await;
    assert_eq!(guide.kind, GuidedKind::Brightfield);
    let image = guide.imaging.unwrap();
    assert!(
        !image.fields.is_empty() && image.aside.is_empty(),
        "{:?}",
        image.aside
    );
    assert!(
        image
            .fields
            .iter()
            .all(|f| f.dab() && f.channels.len() == 5 && !f.display_only)
    );
    let img: GuidedImaging = client
        .call(Call::SaveImages {
            project: project.clone(),
            revision: image.revision,
            assignments: image
                .fields
                .iter()
                .map(|f| ImageAssignment {
                    field: f.id.clone(),
                    sample: "Donor".into(),
                    role: ImageRole::Sample,
                })
                .collect(),
            projection: ImageProjection::Projection,
            field_choice: FieldChoice::NotRecorded,
            manual_pixel_um: None,
            pixel_for_all: false,
            without_brightness: None,
        })
        .await
        .unwrap();
    let markers = img.fields[0]
        .channels
        .iter()
        .enumerate()
        .map(|(i, ch)| ImageMarker {
            marker: ch.name.clone().unwrap(),
            use_as: match i {
                0 => ImageChannelUse::Nuclei,
                1 => ImageChannelUse::Marker,
                _ => ImageChannelUse::NotUsed,
            },
            colour: ch.colour.clone(),
            source_channels: Default::default(),
        })
        .collect();
    let img: GuidedImaging = client
        .call(Call::SaveImageChannels {
            project: project.clone(),
            revision: img.revision,
            markers,
        })
        .await
        .unwrap();
    let img: GuidedImaging = client
        .call(Call::SetImageCellMarkers {
            project: project.clone(),
            revision: img.revision,
            markers: vec![CellMarkerUse {
                channel: 1,
                compartment: CellCompartment::Nucleus,
            }],
        })
        .await
        .unwrap();
    let mut samples = img.samples;
    samples.unit = Some(ImageSampleUnit::Person);
    samples.group_factor = Some("Group".into());
    for row in &mut samples.rows {
        row.factors.insert("Group".into(), "Tissue".into());
    }
    let _: GuidedImaging = client
        .call(Call::SaveImageSamples {
            project: project.clone(),
            revision: img.revision,
            samples,
        })
        .await
        .unwrap();
    finished(
        &client,
        client
            .call(Call::CheckImages {
                author: None,
                project: project.clone(),
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let rev = |a: GuidedAnalysis| a.imaging.unwrap().revision;
    finished(
        &client,
        client
            .call(Call::FindImageCells {
                author: None,
                project: project.clone(),
                revision: rev(read(&client, &project).await),
                settings: FindCellSettings {
                    finder: CellFinder::Classical,
                    dab_rule: Some(
                        [
                            "DAB",
                            "Test batch",
                            "Hand-entered arithmetic examples",
                            "Negative, weak, moderate, strong",
                        ]
                        .map(str::to_string),
                    ),
                    growth_um: 0.,
                    ..Default::default()
                },
                trial: false,
                replace_fixes: false,
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let prepared = read(&client, &project).await;
    let fields = &prepared.imaging.as_ref().unwrap().fields;
    // Hand-entered edit examples exercise persistence and arithmetic only.
    let drawn: GuidedImaging = client
        .call(Call::EditImageCells {
            project: project.clone(),
            revision: rev(prepared.clone()),
            field: fields[0].id.clone(),
            corrections: vec![CellCorrection::Draw {
                outline: vec![[15., 15.], [32., 15.], [32., 32.], [15., 32.]],
                nucleus: None,
            }],
        })
        .await
        .unwrap();
    let blocked = client
        .call::<GuidedImaging>(Call::ConfirmImageCells {
            project: project.clone(),
            revision: drawn.revision,
            hand_counts: vec![],
        })
        .await
        .unwrap_err();
    assert!(
        blocked.to_string().contains("1 nuclei still need"),
        "{blocked}"
    );
    let _: GuidedImaging = client
        .call(Call::UndoImageCellFix {
            project: project.clone(),
            revision: drawn.revision,
        })
        .await
        .unwrap();
    for (index, field) in fields.iter().enumerate() {
        let revision = rev(read(&client, &project).await);
        if index == 0 {
            // Simulate the previous mark's table read still holding the worker.
            let lock = fs::File::options()
                .write(true)
                .open(Path::new(&project).join(".sandhill/images-work.lock"))
                .unwrap();
            lock.lock().unwrap();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                drop(lock);
            });
        }
        let _: GuidedImaging = client
            .call(Call::EditImageCells {
                project: project.clone(),
                revision,
                field: field.id.clone(),
                corrections: [0, 0, 0, 0, 1, 1, 1, 2, 2, 3]
                    .into_iter()
                    .enumerate()
                    .map(|(i, grade)| CellCorrection::Grade {
                        point: [20. + i as f64 * 22., 480.],
                        cell: None,
                        grade,
                    })
                    .collect(),
            })
            .await
            .unwrap();
    }
    let img: GuidedImaging = client
        .call(Call::ConfirmImageCells {
            project: project.clone(),
            revision: rev(read(&client, &project).await),
            hand_counts: vec![],
        })
        .await
        .unwrap();
    let _: GuidedImaging = client
        .call(Call::SaveImageThresholds {
            project: project.clone(),
            revision: img.revision,
            groups_hidden: true,
            thresholds: vec![CellThreshold {
                channel: 1,
                value: 1.,
                method: CellThresholdMethod::Manual,
            }],
            double_positive: None,
            dab_bands: Some([2., 3.]),
        })
        .await
        .unwrap();
    let result = read(&client, &project).await;
    let facts = &result.steps[6].facts;
    let scores = facts["dab_scores"].as_array().unwrap();
    let patients =
        fs::read_to_string(Path::new(&project).join(facts["patients_table"].as_str().unwrap()))
            .unwrap();
    assert!(
        patients.contains("Donor,,12,9,6,3,30,60.0,100.0"),
        "{patients}"
    );
    let total = &scores[0];
    let n = total["total"].as_u64().unwrap();
    assert_eq!(n, fields.len() as u64 * 10);
    assert_eq!(total["percent"], 60.);
    assert_eq!(total["h_score"], 100.);
    let mut bins = [0; 4];
    for score in &scores[1..] {
        for (i, v) in bins.iter_mut().enumerate() {
            *v += score["counts"][i].as_u64().unwrap();
        }
    }
    assert_eq!(bins.iter().sum::<u64>(), n);
    assert_eq!(total["counts"], serde_json::json!(bins));
    assert!(
        (total["h_score"].as_f64().unwrap()
            - 100. * (bins[1] + 2 * bins[2] + 3 * bins[3]) as f64 / n as f64)
            .abs()
            < 1e-8
    );
    assert!(
        (total["percent"].as_f64().unwrap() - 100. * (n - bins[0]) as f64 / n as f64).abs() < 1e-8
    );
    let planned: Value = client
        .call(Call::PlanImageComparison {
            project: project.clone(),
            revision: result.imaging.as_ref().unwrap().revision,
        })
        .await
        .unwrap();
    assert_eq!(planned["measures"][0]["id"], "positive_1");
    assert_eq!(planned["measures"][1]["id"], "h_score");
    let report = sandhill_daemon::quick::guided::report_text(&result, "2026-12-22");
    assert!(report.contains("| Donor | All | All |") && report.contains("H-score"));
    assert!(report.contains("Each patient contributes one value"));
    assert!(report.contains("No automatic nucleus finder"));
    for stray in [
        "a gene is",
        "sampled patches",
        "autofluorescence switch",
        "cells found in",
    ] {
        assert!(!report.contains(stray), "{report}");
    }
    finished(
        &client,
        client
            .call(Call::ReportImageCells {
                project: project.clone(),
                revision: rev(result),
                fields: vec![],
                allow_scheduler_node: false,
            })
            .await
            .unwrap(),
    )
    .await;
    let result = read(&client, &project).await;
    let text =
        fs::read_to_string(Path::new(&project).join(result.report_file.as_ref().unwrap())).unwrap();
    assert!(
        text.contains("Test batch")
            && text.contains("60.00 | 100.00")
            && !text.contains("suggested nuclei")
    );
    // Optional real QuPath cell export paired with the first photo, away from the points.
    let Ok(geojson) = std::env::var("SANDHILL_TEST_HUMAN_QUPATH") else {
        skips::part(
            "the QuPath outline import",
            skips::asked("human nuclear outlines", "SANDHILL_TEST_HUMAN_QUPATH"),
        );
        return;
    };
    let preview: Value = client
        .call(Call::PlanImageQuPathImport {
            project: project.clone(),
            revision: rev(result.clone()),
            field: String::new(),
            geojson: geojson.clone(),
            measurements: None,
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap();
    assert_eq!(preview["cells"], 4);
    let imported: Value = client
        .call(Call::ImportImageQuPath {
            project: project.clone(),
            revision: rev(result),
            field: String::new(),
            geojson,
            measurements: None,
            exclude: false,
            class_regions: Default::default(),
        })
        .await
        .unwrap();
    let apply = |revision| Call::ApplyImageQuPath {
        project: project.clone(),
        revision,
        field: imported["field"].as_str().unwrap().into(),
        use_detections: false,
        complete: false,
        settings: Default::default(),
    };
    let first: GuidedImaging = client
        .call(apply(imported["revision"].as_u64().unwrap()))
        .await
        .unwrap();
    let after = read(&client, &project).await;
    let updated = after.steps[4].facts["full"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["field"] == imported["field"])
        .unwrap();
    assert_eq!(updated["ungraded"], 4);
    assert_eq!(updated["cells"], 14);
    let same: GuidedImaging = client.call(apply(first.revision)).await.unwrap();
    assert_eq!(same.revision, first.revision);
    let _: GuidedImaging = client
        .call(Call::UndoImageCellFix {
            project: project.clone(),
            revision: same.revision,
        })
        .await
        .unwrap();
    let restored = read(&client, &project).await;
    assert!(
        restored.steps[4].facts["full"]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["cells"] == 10 && f["ungraded"] == 0)
    );
}
