use super::model::{ImportImageRequest, RemoteImage, SyncReport};
use super::{ImageService, validation};
use anyhow::{Context, Result, ensure};
use reqwest::{StatusCode, Url, blocking::Client, redirect::Policy};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    path::Path,
    time::Duration,
};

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

/* 	Lấy danh sách Image và kiểm tra ID trùng */
fn fetch_index(client: &Client, base: &Url) -> Result<Vec<RemoteImage>> {
    let response = client
        .get(image_url(base, "index.json")?)
        .timeout(Duration::from_secs(INDEX_TIMEOUT))
        .send()?;

    ensure!(
        response.status() == StatusCode::OK,
        "Cannot fetch image index: {}",
        response.status()
    );

    let mut data = Vec::new();

    response.take(MAX_INDEX_SIZE + 1).read_to_end(&mut data)?;

    ensure!(
        data.len() as u64 <= MAX_INDEX_SIZE,
        "Image index is too large"
    );

    let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data);

    let images: Vec<RemoteImage> =
        serde_json::from_slice(data).context("Invalid image server index.json")?;

    let images = filter_images(images)?;
    let mut ids = HashSet::new();

    for image in &images {
        ensure!(
            ids.insert(image.id.as_str()),
            "Duplicate image ID in catalog: {}",
            image.id
        );
    }

    Ok(images)
}

/* Chuyển Remote Metadata thành Import Request */
fn create_request(image: &RemoteImage) -> Result<ImportImageRequest> {
    ensure!(!image.file.is_empty(), "Empty image filename");
    ensure!(
        image
            .file
            .bytes()
            .all(|c| { c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.') }),
        "Invalid image filename"
    );

    let extension = Path::new(&image.file)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    ensure!(
        matches!(extension.as_str(), "vdi" | "qcow2"),
        "Unsupported image format"
    );
    ensure!(image.size_bytes > 0, "Invalid image size");
    ensure!(
        matches!(image.details.os.as_str(), "ubuntu" | "debian"),
        "Unsupported operating system"
    );

    let request = ImportImageRequest {
        id: image.id.clone(),
        details: image.details.clone(),
        expected_sha256: Some(image.sha256.clone()),
    };

    validation::validate_request(&request)?;

    Ok(request)
}

/* Tải Image trực tiếp xuống disk */
fn download(client: &Client, base: &Url, image: &RemoteImage, target: &Path) -> Result<()> {
    let directory = target.parent().context("Invalid download directory")?;

    ensure!(
        fs2::available_space(directory)? >= image.size_bytes,
        "Insufficient storage for download"
    );

    let response = client.get(image_url(base, &image.file)?).send()?;

    ensure!(
        response.status() == StatusCode::OK,
        "Download failed: {}",
        response.status()
    );

    if let Some(length) = response.content_length() {
        ensure!(length == image.size_bytes, "Invalid Content-Length");
    }

    let limit = image
        .size_bytes
        .checked_add(1)
        .context("Image size overflow")?;

    let mut response = response.take(limit);
    let mut file = File::create_new(target)?;

    let downloaded = io::copy(&mut response, &mut file)?;

    ensure!(
        downloaded == image.size_bytes,
        "Image size mismatch: expected {}, received {}",
        image.size_bytes,
        downloaded
    );

    file.sync_all()?;

    Ok(())
}

/* xác định định dạng phù hợp với host OS */
fn host_image_format() -> Result<&'static str> {
    match std::env::consts::OS {
        "windows" => Ok("vdi"),
        "linux" => Ok("qcow2"),
        os => anyhow::bail!("Unsupported host operating system: {os}"),
    }
}

/* Lọc image */
fn filter_images(images: Vec<RemoteImage>) -> Result<Vec<RemoteImage>> {
    let format = host_image_format()?;

    Ok(images
        .into_iter()
        .filter(|image| {
            Path::new(&image.file)
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case(format))
        })
        .collect())
}

/* Điều phối toàn bộ quá trình đồng bộ */
pub(super) fn synchronize(
    service: &mut ImageService,
    directory: &Path,
    server: &str,
) -> Result<SyncReport> {
    let format = host_image_format()?;
    let client = create_client()?;
    let base = parse_server(server)?;
    let images = fetch_index(&client, &base)?;

    eprintln!("Host OS: {}", std::env::consts::OS);
    eprintln!("Image format: {format}");
    eprintln!("Available images: {}", images.len());

    let mut existing: HashSet<String> = service.list()?
        .into_iter()
        .map(|image| image.id)
        .collect();

    let mut report = SyncReport::default();

    for image in images {
        let result = (|| -> Result<()> {
            let request = create_request(&image)?;
            if existing.contains(&request.id) {
                report.skipped.push(request.id);
                return Ok(());
            }
            let staging = tempfile::Builder::new()
                .prefix(".download-")
                .tempdir_in(directory)?;
            let target = staging.path().join(format!("download.{format}"));
            eprintln!("Downloading {}", image.file);
            download(&client, &base, &image, &target)?;
            ensure!(
                validation::detect_format(&target)?.as_str() == format,
                "Downloaded image format does not match host requirement"
            );
            eprintln!("Importing {}", image.id);
            let metadata = service.import(request, &target)?;
            existing.insert(metadata.id.clone());
            report.imported.push(metadata.id);

            Ok(())
        })();

        if let Err(error) = result {
            report.errors.push(format!("{}: {error:#}", image.id));
        }
    }
    Ok(report)
}
