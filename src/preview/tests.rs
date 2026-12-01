use super::*;
#[test]
fn text_decoding_is_bounded_preserves_unicode_and_rejects_binary() {
    let Content::Text {
        lines, encoding, ..
    } = decode_text("你好 🦀\nsecond\tline".as_bytes(), false).unwrap()
    else {
        panic!()
    };
    assert_eq!(lines[0], "你好 🦀");
    assert_eq!(encoding, "UTF-8");
    let bytes = [
        vec![0xff, 0xfe],
        "Notes 世界"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
    ]
    .concat();
    let Content::Text {
        lines, encoding, ..
    } = decode_text(&bytes, false).unwrap()
    else {
        panic!()
    };
    assert_eq!(lines[0], "Notes 世界");
    assert_eq!(encoding, "UTF-16 LE");
    assert!(decode_text(&[0, 1, 2, 3], false).is_err());
    assert!(decode_text(&[0xff, 0x80], false).is_err());
    let long = "x".repeat(6000);
    let Content::Text {
        lines, truncated, ..
    } = decode_text(long.as_bytes(), false).unwrap()
    else {
        panic!()
    };
    assert_eq!(lines[0].len(), 4096);
    assert!(truncated);
    assert!(decode_text(&[b'a', 0xf0, 0x9f], true).is_ok());
    assert_eq!(kind(Path::new("image.JPG")), Kind::Image);
    assert_eq!(kind(Path::new("install.exe")), Kind::Unsupported);
    assert_eq!(kind(Path::new("page.html")), Kind::Text);
}
#[test]
fn stale_frames_cannot_reopen_closed_or_newer_previews() {
    let mut p = Preview::default();
    p.path = Some("C:\\new.txt".into());
    let current = p.generation.fetch_add(1, Ordering::Relaxed) + 1;
    let (tx, rx) = mpsc::sync_channel(2);
    p.receiver = Some(rx);
    tx.send(Event {
        generation: current - 1,
        result: Ok(Content::Text {
            lines: vec!["old".into()],
            truncated: false,
            encoding: "UTF-8",
        }),
    })
    .unwrap();
    assert!(!p.poll(None));
    assert!(p.lines.is_empty());
    tx.send(Event {
        generation: current,
        result: Ok(Content::Text {
            lines: vec!["current 世界".into()],
            truncated: false,
            encoding: "UTF-8",
        }),
    })
    .unwrap();
    assert!(p.poll(None));
    p.query = TextEdit::new("世界");
    assert_eq!(*p.visible_lines(), vec![0]);
    p.close();
    tx.send(Event {
        generation: current,
        result: Err("old error".into()),
    })
    .unwrap();
    p.poll(None);
    assert!(p.path.is_none());
    assert!(p.error.is_none());
    assert!(p.lines.is_empty());
    assert!(p.pixels.is_none());
}
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "driver-doc-preview-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
#[test]
fn worker_coalesces_new_requests_and_text_prefix_does_not_modify_files() {
    let f = Fixture::new();
    let first = f.0.join("first.txt");
    let latest = f.0.join("latest.txt");
    let bytes = "line with content\n".repeat(40_000);
    std::fs::write(&first, &bytes).unwrap();
    std::fs::write(&latest, "Latest 世界").unwrap();
    let Content::Text {
        truncated, lines, ..
    } = read_text(&first).unwrap()
    else {
        panic!()
    };
    assert!(truncated);
    assert!(lines.len() <= MAX_LINES);
    assert_eq!(std::fs::metadata(&first).unwrap().len(), bytes.len() as u64);
    let mut p = Preview::default();
    p.open(first, Arc::new(|| {}));
    p.open(latest.clone(), Arc::new(|| {}));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while p.loading {
        assert!(std::time::Instant::now() < deadline);
        p.poll(Some(Arc::new(|| {})));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(p.error.is_none(), "{:?}", p.error);
    assert_eq!(p.lines[0], "Latest 世界");
    assert_eq!(p.path.as_ref(), Some(&latest));
    p.close();
    assert!(p.lines.is_empty());
    assert!(p.pixels.is_none());
    assert_eq!(std::fs::read_to_string(latest).unwrap(), "Latest 世界");
}
#[cfg(windows)]
fn bitmap() -> Vec<u8> {
    let mut bytes = vec![0u8; 54];
    bytes[0..2].copy_from_slice(b"BM");
    bytes[2..6].copy_from_slice(&70u32.to_le_bytes());
    bytes[10..14].copy_from_slice(&54u32.to_le_bytes());
    bytes[14..18].copy_from_slice(&40u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&2u32.to_le_bytes());
    bytes[22..26].copy_from_slice(&2u32.to_le_bytes());
    bytes[26..28].copy_from_slice(&1u16.to_le_bytes());
    bytes[28..30].copy_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[255, 0, 0, 255, 255, 255, 0, 0, 0, 0, 255, 0, 255, 0, 0, 0]);
    bytes
}
#[cfg(windows)]
fn pdf() -> Vec<u8> {
    let stream1 = "1 0 0 rg 10 10 100 100 re f";
    let stream2 = "0 0 1 rg 20 20 120 120 re f";
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Resources << >> /Contents 5 0 R >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> /Contents 6 0 R >>"
            .into(),
        format!(
            "<< /Length {} >>\nstream\n{stream1}\nendstream",
            stream1.len()
        ),
        format!(
            "<< /Length {} >>\nstream\n{stream2}\nendstream",
            stream2.len()
        ),
    ];
    let mut bytes = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![0];
    for (i, object) in objects.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len()).as_bytes());
    for offset in &offsets[1..] {
        bytes.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    bytes
}
#[cfg(windows)]
#[test]
fn native_images_and_pdf_pages_render_bounded_pixels_and_release_the_document() {
    let f = Fixture::new();
    let image = f.0.join("fixture.bmp");
    let document = f.0.join("fixture.pdf");
    let original_pdf = pdf();
    std::fs::write(&image, bitmap()).unwrap();
    std::fs::write(&document, &original_pdf).unwrap();
    let generation = AtomicU64::new(1);
    let mut backend = native::Backend::default();
    let Content::Bitmap {
        width,
        height,
        source_width,
        source_height,
        rgba,
        pages,
        ..
    } = backend.open(&image, &generation, 1).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        (width, height, source_width, source_height, pages),
        (2, 2, 2, 2, 0)
    );
    assert_eq!(&rgba[..4], &[255, 0, 0, 255]);
    backend.clear();
    let Content::Bitmap {
        width,
        height,
        pages,
        page,
        ..
    } = backend.open(&document, &generation, 1).unwrap()
    else {
        panic!()
    };
    assert!(height > width);
    assert_eq!((pages, page), (2, 0));
    assert!(width <= MAX_SIDE && height <= MAX_SIDE);
    let Content::Bitmap {
        width,
        height,
        page,
        ..
    } = backend.page(1, &generation, 1).unwrap()
    else {
        panic!()
    };
    assert!(width > height);
    assert_eq!(page, 1);
    assert!(backend.page(2, &generation, 1).is_err());
    generation.store(2, Ordering::Relaxed);
    assert!(backend.page(0, &generation, 1).is_err());
    backend.clear();
    assert_eq!(std::fs::read(document).unwrap(), original_pdf);
    let broken = f.0.join("broken.pdf");
    std::fs::write(&broken, b"not a PDF").unwrap();
    assert!(backend.open(&broken, &generation, 2).is_err());
    backend.clear();
}
