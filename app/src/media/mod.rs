//! Read-only previews of pictures and PDFs (`docs/decisions/files.md`):
//! the daemon serves the original over its page server, the copy goes into
//! a private cache (`cache.rs`), and PDFKit or AppKit shows it
//! (`native.rs`). SVG is drawn into a PNG first, without loading anything
//! it points to. Carried over from `app/src/editor/media.rs`, the parts
//! that draw nothing; the toolbar is in `cells.rs`.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use anyhow::{Context as _, Result, ensure};
use sandhill_proto::PageUrl;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

use crate::daemon::Daemon;

#[allow(
    dead_code,
    reason = "its inventory and clean-up serve Welcome's Resources and Storage, phase 5"
)]
pub mod cache;
pub mod native;
use cache::MediaFile;

const MAX_MEDIA_BYTES: u64 = 512 * 1024 * 1024;
const MAX_SVG_BYTES: u64 = 32 * 1024 * 1024;
const MAX_SVG_PIXELS: u64 = 32 * 1024 * 1024;

pub fn is_media(path: &str) -> bool {
    matches!(
        extension(path).as_str(),
        "pdf" | "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico"
    )
}

fn extension(path: &str) -> String {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Asks the daemon's page server for `path`: the response, read up to its
/// body, and the body's length.
async fn request(port: u16, path: &str) -> Result<(BufReader<tokio::net::TcpStream>, u64)> {
    ensure!(
        path.starts_with('/') && !path.contains(['\r', '\n']),
        "invalid preview address"
    );
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await?;
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .await?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    ensure!(
        line.split_whitespace().nth(1) == Some("200"),
        "the daemon could not serve this file: {}",
        line.trim()
    );
    let mut total = line.len();
    let mut length = None;
    loop {
        line.clear();
        let count = reader.read_line(&mut line).await?;
        total += count;
        ensure!(
            count > 0 && total <= 64 * 1024,
            "invalid preview response headers"
        );
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = Some(value.trim().parse::<u64>()?);
        }
    }
    let length = length.context("the daemon did not provide the preview file size")?;
    Ok((reader, length))
}

/// A small file the daemon serves (an image view's tile), read into
/// memory on the daemon link's runtime: exactly `expected` bytes, or an
/// error.
pub async fn fetch_bytes(daemon: &Daemon, url: PageUrl, expected: u64) -> Result<Vec<u8>> {
    ensure!(
        expected <= MAX_MEDIA_BYTES,
        "this tile is too large to read"
    );
    let url = daemon.reach_page(url).await?;
    crate::daemon::runtime()
        .spawn(async move {
            tokio::time::timeout(
                std::time::Duration::from_secs(120),
                body(url.port, url.path, expected),
            )
            .await
            .context("the transfer timed out")?
        })
        .await?
}

/// [`fetch_bytes`]'s transfer.
async fn body(port: u16, path: String, expected: u64) -> Result<Vec<u8>> {
    let (reader, length) = request(port, &path).await?;
    ensure!(
        length == expected,
        "the daemon sent {length} bytes where {expected} were expected"
    );
    let mut bytes = Vec::with_capacity(expected as usize);
    reader.take(length + 1).read_to_end(&mut bytes).await?;
    ensure!(
        bytes.len() as u64 == expected,
        "the transfer was incomplete or the file changed; open it again"
    );
    Ok(bytes)
}

async fn download(port: u16, path: String, svg: bool) -> Result<MediaFile> {
    let (reader, length) = request(port, &path).await?;
    let limit = if svg { MAX_SVG_BYTES } else { MAX_MEDIA_BYTES };
    ensure!(
        length <= limit,
        "this file is too large to preview (limit {} MiB)",
        limit / 1024 / 1024
    );
    let (cached, file) = MediaFile::create()?;
    let mut file = tokio::fs::File::from_std(file);
    let copied = tokio::io::copy(&mut reader.take(length + 1), &mut file).await?;
    ensure!(
        copied == length,
        "the preview transfer was incomplete or the file changed; reopen it"
    );
    file.flush().await?;
    drop(file);
    if svg {
        return tokio::task::spawn_blocking(move || rasterize_svg(cached)).await?;
    }
    Ok(cached)
}

/// usvg does not execute scripts. Explicitly deny filesystem/URL image resolvers,
/// including relative hrefs; embedded data images remain part of the document.
fn rasterize_svg(file: MediaFile) -> Result<MediaFile> {
    let data = std::fs::read(&file.0)?;
    std::fs::write(&file.0, rasterize_svg_bytes(&data)?)?;
    Ok(file)
}

pub fn rasterize_svg_bytes(data: &[u8]) -> Result<Vec<u8>> {
    let mut options = resvg::usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    static FONTS: LazyLock<Arc<resvg::usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut fonts = resvg::usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    });
    options.fontdb = FONTS.clone();
    let tree = resvg::usvg::Tree::from_data(data, &options).context("invalid SVG")?;
    let size = tree.size().to_int_size();
    ensure!(
        u64::from(size.width()) * u64::from(size.height()) <= MAX_SVG_PIXELS,
        "SVG dimensions exceed the preview limit"
    );
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size.width(), size.height())
        .context("SVG has no drawable size")?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap.encode_png()?)
}

/// Whether a preview is a PDF.
pub fn is_pdf(path: &str) -> bool {
    extension(path) == "pdf"
}

/// Copies `path` from the daemon into the private cache (an SVG drawn into
/// a PNG), for the preview to open; on the daemon link's runtime.
pub async fn load(daemon: &Daemon, path: String) -> Result<MediaFile> {
    let svg = extension(&path) == "svg";
    let url = daemon.serve_file(path).await?;
    crate::daemon::runtime()
        .spawn(async move {
            tokio::time::timeout(
                std::time::Duration::from_secs(120),
                download(url.port, url.path, svg),
            )
            .await
            .context("preview transfer timed out")?
        })
        .await?
}

#[cfg(test)]
mod tests {
    use super::{MediaFile, download, is_media, rasterize_svg, rasterize_svg_bytes};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn extensions_are_case_insensitive_and_not_suffix_guesses() {
        for ext in [
            "PDF", "sVg", "PNG", "jpg", "JPEG", "GIF", "WebP", "BMP", "TIF", "TIFF", "ICO",
        ] {
            assert!(is_media(&format!("/实验 #1/report.{ext}")));
        }
        for path in ["plot.png.txt", "pdf", "/png/file", "report.html"] {
            assert!(!is_media(path));
        }
    }

    #[test]
    fn svg_external_images_are_not_resolved() {
        let (file, _) = MediaFile::create().unwrap();
        std::fs::write(&file.0, br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><script>throw 1</script><image href="file:///etc/passwd" width="2" height="2"/><image href="https://example.com/a.png" width="2" height="2"/><rect width="2" height="2" fill="red"/></svg>"#).unwrap();
        let raster = rasterize_svg(file).unwrap();
        let (baseline, _) = MediaFile::create().unwrap();
        std::fs::write(&baseline.0, br#"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><rect width="2" height="2" fill="red"/></svg>"#).unwrap();
        let baseline = rasterize_svg(baseline).unwrap();
        assert_eq!(
            std::fs::read(&raster.0).unwrap(),
            std::fs::read(&baseline.0).unwrap()
        );
    }

    /// Plotting libraries (matplotlib, scanpy's spatial plots) put each
    /// picture in an SVG as an embedded PNG; only the axes are vectors.
    #[test]
    fn svg_embedded_pictures_are_drawn() {
        use base64::Engine;
        let mut red = resvg::tiny_skia::Pixmap::new(1, 1).unwrap();
        red.fill(resvg::tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        let png = base64::engine::general_purpose::STANDARD.encode(red.encode_png().unwrap());
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="data:image/png;base64,{png}"/></svg>"#
        );
        let drawn =
            resvg::tiny_skia::Pixmap::decode_png(&rasterize_svg_bytes(svg.as_bytes()).unwrap())
                .unwrap();
        let pixel = drawn.pixel(2, 2).unwrap();
        assert_eq!(
            (pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()),
            (255, 0, 0, 255)
        );
    }

    #[tokio::test]
    async fn binary_transport_preserves_bytes_and_private_cache_lifetime() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("实验 #1.PDF");
        let bytes = b"%PDF-1.7\n\x00\xff\x80\r\n";
        std::fs::write(&path, bytes).unwrap();
        let pages = sandhill_daemon::pages::Pages::open(tmp.path()).unwrap();
        let url = pages.serve(&path).await.unwrap();
        let cached = download(url.port, url.path, false).await.unwrap();
        assert_eq!(std::fs::read(&cached.0).unwrap(), bytes);
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&cached.0).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let cache_path = cached.0.clone();
        drop(cached);
        assert!(!cache_path.exists());
    }

    /// An image view's tile comes into memory whole, or not at all.
    #[tokio::test]
    async fn tiles_are_read_into_memory_at_their_expected_size() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("tile.bin");
        let bytes: Vec<u8> = (0..16_u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let pages = sandhill_daemon::pages::Pages::open(tmp.path()).unwrap();
        let url = pages.serve(&path).await.unwrap();
        let read = super::body(url.port, url.path.clone(), 16).await.unwrap();
        assert_eq!(read, bytes);
        let error = super::body(url.port, url.path, 24).await.err().unwrap();
        assert!(error.to_string().contains("expected"), "{error:#}");
    }

    #[tokio::test]
    async fn truncated_binary_transfers_are_rejected() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            assert!(stream.read(&mut request).await.unwrap() > 0);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nabc")
                .await
                .unwrap();
        });
        let error = download(port, "/preview".into(), false)
            .await
            .err()
            .unwrap();
        assert!(error.to_string().contains("incomplete"), "{error:#}");
        server.await.unwrap();
    }
}
