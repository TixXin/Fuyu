use std::{io::Cursor, net::IpAddr, rc::Rc, sync::{Arc, OnceLock}, time::Duration};

use app_kit::image::{Decoded, Frame, LoadPicture, Trouble};
use gpui::Global;
use image::{ImageFormat, ImageReader, Limits};
use reqwest::{Client, Url, dns::{Addrs, Name, Resolve, Resolving}, header, redirect};
use tokio::{runtime::Runtime, sync::Semaphore, task::JoinSet};

const LIMIT: usize = 4 << 20;
const SIDE: u32 = 4096;
const DISPLAY: u32 = 1024;

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            a != 0 && a < 224 && !v4.is_loopback() && !v4.is_private() && !v4.is_link_local() && !v4.is_documentation()
                && !matches!((a, b, c), (100, 64..=127, _) | (198, 18..=19, _) | (192, 0, 0) | (192, 88, 99))
        }
        IpAddr::V6(v6) => {
            let [a, b, ..] = v6.segments();
            (0x2000..0x4000).contains(&a) && a != 0x2002 && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
        }
    }
}

struct Names;

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let addresses: Vec<_> = found.filter(|address| public(address.ip())).collect();
            if addresses.is_empty() {
                return Err("no public address".into());
            }
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

fn address(key: &str) -> Result<Url, Trouble> {
    let url = Url::parse(key).map_err(|_| Trouble::Blocked)?;
    let domain = url.domain().ok_or(Trouble::Blocked)?.trim_end_matches('.');
    if key.len() > 4096 || url.scheme() != "https" || url.port().is_some() || !url.username().is_empty() || url.password().is_some()
        || !domain.contains('.') || domain.ends_with(".localhost") || domain.ends_with(".local")
    {
        return Err(Trouble::Blocked);
    }
    Ok(url)
}

fn format(mime: &str) -> Result<ImageFormat, Trouble> {
    match mime.split(';').next().unwrap_or_default().trim().to_ascii_lowercase().as_str() {
        "image/png" => Ok(ImageFormat::Png),
        "image/jpeg" => Ok(ImageFormat::Jpeg),
        "image/webp" => Ok(ImageFormat::WebP),
        _ => Err(Trouble::Blocked),
    }
}

fn add(bytes: &mut Vec<u8>, chunk: &[u8]) -> Result<(), Trouble> {
    if chunk.len() > LIMIT.saturating_sub(bytes.len()) {
        return Err(Trouble::TooBig);
    }
    bytes.extend_from_slice(chunk);
    Ok(())
}

async fn fetch(client: Client, url: Url) -> Result<(ImageFormat, Vec<u8>), Trouble> {
    let mut reply = client.get(url).send().await.map_err(|_| Trouble::Missing)?;
    if !reply.status().is_success() {
        return Err(Trouble::Missing);
    }
    let mime = reply.headers().get(header::CONTENT_TYPE).and_then(|s| s.to_str().ok()).ok_or(Trouble::Blocked)?;
    let kind = format(mime)?;
    if reply.content_length().is_some_and(|n| n > LIMIT as u64) {
        return Err(Trouble::TooBig);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(|_| Trouble::Broken)? {
        add(&mut bytes, &chunk)?;
    }
    Ok((kind, bytes))
}

fn decode(kind: ImageFormat, bytes: Vec<u8>) -> Result<Decoded, Trouble> {
    if image::guess_format(&bytes).ok() != Some(kind) {
        return Err(Trouble::Broken);
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), kind);
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIDE);
    limits.max_image_height = Some(SIDE);
    limits.max_alloc = Some(64 << 20);
    reader.limits(limits);
    let image = reader.decode().map_err(|error| match error {
        image::ImageError::Limits(_) => Trouble::TooBig,
        _ => Trouble::Broken,
    })?;
    let (width, height) = (image.width(), image.height());
    let small = if width.max(height) > DISPLAY { image.thumbnail(DISPLAY, DISPLAY) } else { image };
    let mut bgra = small.to_rgba8().into_raw();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let frame = Frame { width: small.width(), height: small.height(), bgra, delay: Duration::ZERO };
    Ok(Decoded { width, height, frames: vec![frame] })
}

struct Worker(Option<(Runtime, Client)>);

impl Worker {
    fn start() -> Option<(Runtime, Client)> {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().ok()?;
        let client = Client::builder().no_proxy().redirect(redirect::Policy::none()).dns_resolver(Arc::new(Names))
            .connect_timeout(Duration::from_secs(4)).timeout(Duration::from_secs(12)).build().ok()?;
        Some((runtime, client))
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Some((runtime, _)) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

#[derive(Default)]
struct Downloads(Arc<OnceLock<Worker>>);

impl Global for Downloads {}

pub(crate) fn remote_loader() -> LoadPicture {
    let slots = Arc::new(Semaphore::new(3));
    Rc::new(move |wanted, cx| {
        let (worker, slots) = (cx.default_global::<Downloads>().0.clone(), slots.clone());
        cx.background_executor().spawn(async move {
            let url = address(&wanted.key)?;
            let _slot = slots.acquire().await.map_err(|_| Trouble::NoRoom)?;
            let worker = worker.get_or_init(|| Worker(Worker::start()));
            let (runtime, client) = worker.0.as_ref().ok_or(Trouble::NoRoom)?;
            let mut fetching = JoinSet::new();
            fetching.spawn_on(fetch(client.clone(), url), runtime.handle());
            let (kind, bytes) = fetching.join_next().await.and_then(Result::ok).ok_or(Trouble::Missing)??;
            decode(kind, bytes)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_https_images_and_matching_content_are_accepted() {
        assert!(address("https://example.org/a.png").is_ok());
        for bad in ["http://example.org/x", "https://user@example.org/x", "https://localhost/x", "https://127.0.0.1/x"] {
            assert!(address(bad).is_err());
        }
        for ip in ["10.0.0.1", "169.254.0.1", "::1", "::ffff:127.0.0.1", "fc00::1"] {
            assert!(!public(ip.parse().unwrap()));
        }
        assert_eq!(format("image/svg+xml"), Err(Trouble::Blocked));
        let mut bytes = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 1, image::Rgba([1, 2, 3, 255])).write_to(&mut bytes, ImageFormat::Png).unwrap();
        assert_eq!(decode(ImageFormat::Jpeg, bytes.get_ref().clone()).err(), Some(Trouble::Broken));
        let raw = decode(format("image/png; charset=binary").unwrap(), bytes.into_inner()).unwrap();
        assert_eq!(&raw.frames[0].bgra[..4], &[3, 2, 1, 255]);
    }

    #[test]
    fn the_download_limit_also_applies_without_a_length_header() {
        let mut bytes = vec![0; LIMIT - 1];
        assert_eq!(add(&mut bytes, &[1]), Ok(()));
        assert_eq!(add(&mut bytes, &[2]), Err(Trouble::TooBig));
        assert_eq!(bytes.len(), LIMIT);
    }
}
