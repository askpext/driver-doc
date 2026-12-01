use super::*;
use std::io::{Read, Write};
pub(super) fn content_range(value: &str) -> Option<(u64, u64, u64)> {
    let (span, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = span.split_once('-')?;
    let (start, end, total) = (start.parse().ok()?, end.parse().ok()?, total.parse().ok()?);
    if start > end || end >= total {
        return None;
    }
    Some((start, end, total))
}
fn commit(job: &Job) -> Result<PathBuf, String> {
    #[cfg(windows)]
    native::unhide(&job.part());
    let original = Path::new(&job.name);
    let stem = original.file_stem().unwrap_or_default().to_string_lossy();
    let extension = original
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 0..1000 {
        let name = if i == 0 {
            job.name.clone()
        } else {
            format!("{stem} ({i}){extension}")
        };
        let destination = job.folder.join(name);
        #[cfg(windows)]
        let result = native::rename(&job.part(), &destination, false);
        #[cfg(not(windows))]
        let result = std::fs::hard_link(job.part(), &destination)
            .and_then(|_| std::fs::remove_file(job.part()));
        match result {
            Ok(()) => return Ok(destination),
            Err(e)
                if matches!(e.raw_os_error(), Some(80 | 183))
                    || e.kind() == std::io::ErrorKind::AlreadyExists =>
            {
                continue;
            }
            Err(e) => return Err(format!("Could not finalize the download: {e}")),
        }
    }
    Err("Too many files with this name. Choose another destination.".into())
}
fn open_part(job: &Job, restart: bool) -> Result<std::fs::File, String> {
    let path = job.part();
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    if path.exists() {
        options
            .open(&path)
            .map_err(|e| e.to_string())
            .and_then(|file| {
                if restart {
                    file.set_len(0).map_err(|e| e.to_string())?;
                }
                Ok(file)
            })
    } else {
        options
            .create_new(true)
            .open(&path)
            .map_err(|e| e.to_string())
    }
}
pub(super) fn download(
    mut job: Job,
    control: Arc<AtomicU8>,
    transport: &mut impl Transport,
    mut emit: impl FnMut(NetworkEvent),
) -> Job {
    use std::io::{Seek, SeekFrom};
    let run = (|| -> Result<(), String> {
        #[cfg(windows)]
        let url = native::parse(&job.url)?;
        #[cfg(not(windows))]
        let url = Url {
            source: job.url.clone(),
            host: job.host.clone(),
            target: "/".into(),
            port: 80,
            secure: false,
        };
        let mut file = open_part(&job, false)?;
        drop(file);
        #[cfg(windows)]
        native::mark(&job.part())?;
        file = open_part(&job, false)?;
        let restart = job.restart_only || job.validator.is_none();
        let mut offset = if restart {
            0
        } else {
            file.metadata().map_err(|e| e.to_string())?.len()
        };
        let mut started = Instant::now();
        let mut start_bytes = offset;
        let mut last = Instant::now();
        for _ in 0..64 {
            if control.load(Ordering::Relaxed) != 0 {
                file.sync_all().map_err(|e| e.to_string())?;
                return Ok(());
            }
            let saved_validator = job.validator.clone();
            let range = if offset > 0 {
                saved_validator.as_deref().map(|v| (offset, v))
            } else {
                None
            };
            let mut response = transport.get(&url, range)?;
            if control.load(Ordering::Relaxed) != 0 {
                return Ok(());
            }
            let headers = &response.headers;
            if headers
                .encoding
                .as_deref()
                .is_some_and(|v| !v.is_empty() && !v.eq_ignore_ascii_case("identity"))
            {
                return Err(
                    "The server ignored identity encoding; this response cannot be safely resumed."
                        .into(),
                );
            }
            if headers.status != 200 && headers.status != 206 {
                if headers.status == 416 {
                    job.restart_only = true;
                }
                return Err(format!(
                    "Server returned HTTP {}.{}",
                    headers.status,
                    if headers.status == 416 {
                        " Restart is required."
                    } else {
                        ""
                    }
                ));
            }
            let response_bytes;
            if headers.status == 206 {
                let (start, end, total) = headers
                    .range
                    .as_deref()
                    .and_then(content_range)
                    .ok_or("The server returned an invalid byte range.")?;
                if start != offset || range.is_none() && start != 0 {
                    return Err(
                        "The server returned a different range. Restart this download.".into(),
                    );
                }
                if offset > 0
                    && headers
                        .validator
                        .as_ref()
                        .zip(saved_validator.as_ref())
                        .is_some_and(|(a, b)| a != b)
                {
                    job.restart_only = true;
                    return Err(
                        "The file changed on the server. Restart to download the current version."
                            .into(),
                    );
                }
                response_bytes = end - start + 1;
                if offset > 0 && job.total.is_some_and(|old| old != total) {
                    job.restart_only = true;
                    return Err("The remote file size changed. Restart this download.".into());
                }
                if headers.length.is_some_and(|n| n != response_bytes) {
                    return Err("Response length does not match its byte range.".into());
                }
                job.total = Some(total);
            } else {
                if offset > 0 {
                    job.error =
                        Some("The server restarted this download from the beginning.".into());
                    started = Instant::now();
                    start_bytes = 0;
                }
                offset = 0;
                response_bytes = headers.length.unwrap_or(u64::MAX);
                job.total = headers.length;
                file.set_len(0).map_err(|e| e.to_string())?;
            }
            file.set_len(offset).map_err(|e| e.to_string())?;
            file.seek(SeekFrom::Start(offset))
                .map_err(|e| e.to_string())?;
            job.validator = headers.validator.clone();
            job.restart_only = job.validator.is_none() || headers.no_ranges;
            if offset == 0 {
                if let Some(name) = &headers.name {
                    job.name = sanitize_name(name);
                }
            }
            job.done = offset;
            job.status = Status::Downloading;
            emit(NetworkEvent::Headers(job.clone()));
            let mut received = 0u64;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                if control.load(Ordering::Relaxed) != 0 {
                    file.sync_all().map_err(|e| e.to_string())?;
                    return Ok(());
                }
                let count = response
                    .body
                    .read(&mut buffer)
                    .map_err(|e| format!("Connection interrupted: {e}"))?;
                if count == 0 {
                    break;
                }
                received = received
                    .checked_add(count as u64)
                    .ok_or("Download size overflow.")?;
                if received > response_bytes {
                    return Err("The server sent more bytes than it advertised.".into());
                }
                file.write_all(&buffer[..count])
                    .map_err(|e| format!("Could not write the download: {e}"))?;
                offset = offset
                    .checked_add(count as u64)
                    .ok_or("Download size overflow.")?;
                job.done = offset;
                if last.elapsed() >= std::time::Duration::from_millis(250) {
                    let speed = if started.elapsed().as_secs_f64() >= 0.5 {
                        Some(
                            offset.saturating_sub(start_bytes) as f64
                                / started.elapsed().as_secs_f64(),
                        )
                    } else {
                        None
                    };
                    emit(NetworkEvent::Progress {
                        id: job.id.clone(),
                        done: offset,
                        total: job.total,
                        speed,
                    });
                    last = Instant::now();
                }
            }
            if response_bytes != u64::MAX && received != response_bytes {
                return Err(
                    "The connection ended before the response was complete. Resume to try again."
                        .into(),
                );
            }
            if job.total.is_some_and(|total| offset < total) {
                if job.validator.is_none() {
                    job.restart_only = true;
                    return Err("The server returned only a segment without a resume validator. Restart is required.".into());
                }
                continue;
            }
            if job.total.is_some_and(|total| offset != total) {
                return Err("The completed byte count does not match the file size.".into());
            }
            file.flush()
                .and_then(|_| file.sync_all())
                .map_err(|e| e.to_string())?;
            drop(file);
            if control.load(Ordering::Relaxed) != 0 {
                return Ok(());
            }
            let saved = commit(&job)?;
            job.name = saved
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            job.saved = Some(saved);
            job.done = offset;
            job.total = Some(offset);
            job.status = Status::Complete;
            return Ok(());
        }
        Err("The server returned too many small segments. Resume to continue.".into())
    })();
    let stopped = control.load(Ordering::Relaxed);
    job.speed = None;
    job.eta = None;
    if job.status != Status::Complete {
        job.done = std::fs::metadata(job.part()).map(|m| m.len()).unwrap_or(0);
        if stopped == 2 {
            job.status = Status::Cancelled;
            match std::fs::remove_file(job.part()) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    job.status = Status::Failed;
                    job.error = Some(format!("Could not remove the partial file: {e}"));
                }
            }
        } else if stopped == 1 {
            job.status = Status::Paused;
        } else {
            job.status = Status::Failed;
            if let Err(e) = run {
                job.error = Some(e);
            }
        }
    }
    job
}
