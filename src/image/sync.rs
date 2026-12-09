use anyhow::{ensure, Context, Result};
use reqwest::{StatusCode, Url, blocking::Client, redirect::Policy};
use std::{collections::{HashMap, HashSet}, fs::File, io::{self, Read}, path::Path, time::{Duration, Instant}};
use super::{ImageService, validation};
use super::model::{ImageMetadata, ImportImageRequest, RemoteImage, SyncReport};

const MAX_INDEX_SIZE: u64 = 1024 * 1024;
const CONNECT_TIMEOUT: u64 = 5;
const INDEX_TIMEOUT: u64 = 30;
const DOWNLOAD_TIMEOUT: u64 = 7200;

/* Khởi tạo HTTP Client */
fn create_client() -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(CONNECT_TIMEOUT))
        .timeout(Duration::from_secs(DOWNLOAD_TIMEOUT))
        .redirect(Policy::none())
        .build()?)
}

/* Xác minh địa chỉ File Server */
fn parse_server(server: &str) -> Result<Url> {
    let url = Url::parse(server)?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.username().is_empty()
            && url.password().is_none(),
        "Invalid image server URL"
    );
    Ok(url)
}

/* Tạo URL tải Image */
fn image_url(base: &Url, file: &str) -> Result<Url> {
    let mut url = base.clone();
    url.path_segments_mut()
        .map_err(|_| anyhow::anyhow!("Invalid image server URL"))?
        .pop_if_empty()
        .push(file);
    Ok(url)
}

fn parse_index(data: &[u8]) -> Result<Vec<RemoteImage>> {
    let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(data);
    let images: Vec<RemoteImage> = serde_json::from_slice(data).context("Invalid image server index.json")?;
    let mut ids = HashSet::new();
    let mut selected = Vec::new();

    eprintln!("[INFO] [Image] Catalog entries: {}", images.len());
    eprintln!("[INFO] [Image] Selecting QCOW2 base images");

    for image in images {
        let extension = Path::new(&image.file).extension().and_then(|value| value.to_str()).unwrap_or_default();

        if !extension.eq_ignore_ascii_case("qcow2") {
            eprintln!("[INFO] [Image] Skipping {}", image.file);
            continue;
        }
        ensure!(ids.insert(image.id.clone()), "Duplicate QCOW2 image ID in catalog: {}", image.id);
        eprintln!("[INFO] [Image] Selected {}", image.file);
        selected.push(image);
    }
    ensure!(!selected.is_empty(), "No QCOW2 images found in catalog");
    eprintln!("[INFO] [Image] Selected {} QCOW2 images", selected.len());
    Ok(selected)
}


/* 	Lấy danh sách Image và kiểm tra ID trùng */
fn fetch_index(client: &Client, base: &Url) -> Result<Vec<RemoteImage>> {
    let response = client.get(image_url(base, "index.json")?).timeout(Duration::from_secs(INDEX_TIMEOUT)).send()?;
    ensure!(response.status() == StatusCode::OK, "Cannot fetch image index: {}", response.status());
    let mut data = Vec::new();
    response.take(MAX_INDEX_SIZE + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= MAX_INDEX_SIZE, "Image index is too large");
    parse_index(&data)
}

/* Chuyển Remote Metadata thành Import Request */
fn create_request(image: &RemoteImage) -> Result<ImportImageRequest> {
    ensure!(!image.file.is_empty(), "Empty image filename");
    ensure!(image.file.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')), "Invalid image filename");
    ensure!(Path::new(&image.file).extension().and_then(|value| value.to_str()).is_some_and(|value| value.eq_ignore_ascii_case("qcow2")), "Only QCOW2 images are supported");
    ensure!(image.size_bytes > 0, "Invalid image size");

    eprintln!("[INFO] [Image] Validating image {}", image.id);
    eprintln!("[INFO] [Image] Guest OS: {:?}", image.details.os);
    eprintln!("[INFO] [Image] Architecture: {}", image.details.architecture);
    eprintln!("[INFO] [Image] Capabilities: {:?}", image.capabilities);

    let request = ImportImageRequest {
        id: image.id.clone(),
        details: image.details.clone(),
        expected_sha256: Some(image.sha256.clone()),
        capabilities: image.capabilities,
    };

    validation::validate_request(&request)?;

    if image.capabilities.supports_monitoring() {
        eprintln!("[INFO] [Image] Image supports managed provisioning");
    } else {
        eprintln!("[INFO] [Image] Image available for direct boot only");
    }

    eprintln!("[INFO] [Image] Tailcat capability: {}", image.capabilities.tailcat);
    eprintln!("[INFO] [Image] Image {} validated successfully", image.id);

    Ok(request)
}

fn check_existing(local: &ImageMetadata, remote: &RemoteImage) -> Result<()> {
    ensure!(local.sha256.eq_ignore_ascii_case(&remote.sha256), "Image checksum conflict: ID {} already exists with different content. Publish a new image ID", remote.id);
    ensure!(local.file_size_bytes == remote.size_bytes, "Image size conflict: ID {} already exists with a different size. Publish a new image ID", remote.id);
    Ok(())
}

/* Tải Image trực tiếp xuống disk */
fn download(client: &Client, base: &Url, image: &RemoteImage, target: &Path) -> Result<()> {
    let started = Instant::now();
    let directory = target.parent().context("Invalid download directory")?;
    let available = fs2::available_space(directory)?;

    eprintln!("[INFO] [Image] Downloading {}: {} bytes", image.id, image.size_bytes);
    eprintln!("[INFO] [Image] Available storage: {} bytes", available);

    ensure!(available >= image.size_bytes, "Insufficient storage for download");

    let response = client.get(image_url(base, &image.file)?).send()?;
    ensure!(response.status() == StatusCode::OK, "Download failed: {}", response.status());

    if let Some(length) = response.content_length() {
        ensure!(length == image.size_bytes, "Invalid Content-Length");
    }

    let limit = image.size_bytes.checked_add(1).context("Image size overflow")?;
    let mut response = response.take(limit);
    let mut file = File::create_new(target)?;
    let downloaded = io::copy(&mut response, &mut file)?;

    ensure!(downloaded == image.size_bytes, "Image size mismatch: expected {}, received {}", image.size_bytes, downloaded);

    file.sync_all()?;
    eprintln!("[INFO] [Image] Downloaded {} bytes for {} in {} ms", downloaded, image.id, started.elapsed().as_millis());
    Ok(())
}

/* Điều phối toàn bộ quá trình đồng bộ */
pub(super) fn synchronize(service: &mut ImageService, directory: &Path, server: &str) -> Result<SyncReport> {
    let client = create_client()?;
    let base = parse_server(server)?;

    eprintln!("[INFO] [Image] Fetching image catalog");

    let images = fetch_index(&client, &base)?;
    let existing: HashMap<String, ImageMetadata> = service.list()?.into_iter().map(|image| (image.id.clone(), image)).collect();
    let mut report = SyncReport::default();

    eprintln!("[INFO] [Image] Catalog format: QCOW2");
    eprintln!("[INFO] [Image] Remote images: {}", images.len());
    eprintln!("[INFO] [Image] Local images: {}", existing.len());

    for image in images {
        let result = (|| -> Result<()> {
            let request = create_request(&image)?;

            if let Some(local) = existing.get(&request.id) {
                eprintln!("[INFO] [Image] Checking existing image {}", request.id);
                check_existing(local, &image)?;
                if local.capabilities != image.capabilities {
                    service.update_capabilities(&request.id, image.capabilities)?;
                }
                eprintln!("[INFO] [Image] Skipping download for {}: image matches catalog", request.id);
                report.skipped.push(request.id);
                return Ok(());
            }

            let staging = tempfile::Builder::new().prefix(".download-").tempdir_in(directory)?;
            let target = staging.path().join("download.qcow2");

            download(&client, &base, &image, &target)?;
            validation::validate_qcow2(&target)?;

            let metadata = service.import(request, &target)?;
            report.imported.push(metadata.id);

            Ok(())
        })();

        if let Err(error) = result {
            let message = format!("{}: {error:#}", image.id);
            eprintln!("[WARN] [Image] Synchronization failed: {message:?}");
            report.errors.push(message);
        }
    }
    Ok(report)
}
