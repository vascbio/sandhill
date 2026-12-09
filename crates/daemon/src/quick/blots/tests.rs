use super::*;

#[test]
fn imagers_own_files_and_imagej_plots_are_set_aside_with_how_to_export() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("blot1_PSA.tif"), b"first").unwrap();
    fs::write(root.join("copy of PSA.tif"), b"first").unwrap();
    fs::write(root.join("blot1.scn"), b"scn").unwrap();
    fs::write(root.join("Plots of blot1.tif"), b"plots").unwrap();
    fs::write(root.join("notes.txt"), b"notes").unwrap();
    let found = find(root).unwrap();
    assert_eq!(
        found
            .pictures
            .iter()
            .map(|p| p.relative.as_str())
            .collect::<Vec<_>>(),
        ["blot1_PSA.tif"]
    );
    let reasons: Vec<(&str, &str)> = found
        .aside
        .iter()
        .map(|a| (a.file.as_str(), a.reason.as_str()))
        .collect();
    assert_eq!(reasons.len(), 3);
    assert!(reasons[0].0 == "Plots of blot1.tif" && reasons[0].1.contains("ImageJ"));
    assert!(reasons[1].0 == "blot1.scn" && reasons[1].1.contains("Export for Analysis"));
    assert!(reasons[2].0 == "copy of PSA.tif" && reasons[2].1.contains("blot1_PSA.tif"));
}
