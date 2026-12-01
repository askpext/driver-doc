use super::*;
fn text(t: &str) -> Content {
    Content::Text(t.into())
}
#[test]
fn capture_requires_opt_in_skips_existing_content_and_ignores_own_copies() {
    let mut cursor = CaptureCursor::default();
    assert!(!cursor.needs_read(10));
    cursor.set(true, 10);
    assert!(!cursor.needs_read(10));
    assert!(cursor.needs_read(11));
    cursor.acknowledge(11);
    assert!(!cursor.needs_read(11));
    cursor.acknowledge(12);
    assert!(
        !cursor.needs_read(12),
        "copying a saved entry does not create a new item"
    );
    cursor.set(false, 12);
    assert!(!cursor.needs_read(13));
    cursor.set(true, 14);
    assert!(
        !cursor.needs_read(14),
        "resume never imports content copied while paused"
    );
    assert!(cursor.needs_read(15));
    assert!(cursor.needs_read(15), "a failed clipboard lock can retry");
}
#[test]
fn history_deduplicates_refreshes_and_expires_without_evicting_pins() {
    let mut h = History::default();
    assert!(h.insert(text("hello"), 1));
    assert!(h.insert(text("world"), 2));
    let id = h.entries[1].id;
    Arc::make_mut(&mut h.entries[1]).pinned = true;
    assert!(h.insert(text("hello"), 10));
    assert_eq!(h.entries.len(), 2);
    assert_eq!(h.entries[0].id, id);
    assert_eq!(h.entries[0].captured, 10);
    h.prune(EXPIRY + 3);
    assert_eq!(h.entries.len(), 1);
    assert!(h.entries[0].pinned);
    assert!(!h.insert(text("   "), 1));
    assert!(!h.insert(text("a\0b"), 1));
}
#[test]
fn history_bounds_count_bytes_and_refuses_when_all_capacity_is_pinned() {
    let mut h = History::default();
    for i in 0..120 {
        h.insert(text(&format!("item {i}")), i);
    }
    assert_eq!(h.entries.len(), MAX_ITEMS);
    assert_eq!(h.entries[0].content, text("item 119"));
    for e in &mut h.entries {
        Arc::make_mut(e).pinned = true;
    }
    assert!(!h.insert(text("cannot evict"), 121));
    assert_eq!(h.entries.len(), 100);
    assert!(
        !Content::Image {
            width: 8192,
            height: 8192,
            rgba: vec![]
        }
        .valid()
    );
    assert!(!Content::Text("x".repeat(MAX_TEXT + 1)).valid());
    let mut h = History::default();
    for i in 0..6 {
        let mut rgba = vec![i; MAX_IMAGE];
        rgba[0] = i;
        h.insert(
            Content::Image {
                width: 2048,
                height: 1024,
                rgba,
            },
            i as u64,
        );
    }
    assert_eq!(h.entries.len(), 4);
    assert_eq!(
        h.entries.iter().map(|e| e.content.bytes()).sum::<usize>(),
        MAX_BYTES
    );
}
#[test]
fn pinned_binary_codec_rejects_truncation_and_retains_only_pins() {
    let mut h = History::default();
    h.insert(text("你好 🦀\nhttps://example.com"), 1);
    Arc::make_mut(&mut h.entries[0]).pinned = true;
    h.insert(
        Content::Image {
            width: 1,
            height: 1,
            rgba: vec![10, 20, 30, 255],
        },
        2,
    );
    Arc::make_mut(&mut h.entries[0]).pinned = true;
    h.insert(text("not saved"), 3);
    let encoded = encode_pins(&h);
    let decoded = decode_pins(&encoded).unwrap();
    assert_eq!(decoded.entries.len(), 2);
    assert!(decoded.entries.iter().all(|e| e.pinned));
    assert_eq!(decoded.entries[0].content, h.entries[1].content);
    for len in 0..encoded.len() {
        assert!(decode_pins(&encoded[..len]).is_none());
    }
    let mut bad = encoded;
    bad.extend_from_slice(&[1]);
    assert!(decode_pins(&bad).is_none());
}
#[test]
fn search_and_filters_include_full_unicode_text_and_images() {
    let mut s = ClipboardState::default();
    let mut h = History::default();
    h.insert(text("Résumé for 世界"), 1);
    h.insert(
        Content::Image {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        },
        2,
    );
    s.entries = h.entries;
    s.query = TextEdit::new("世界");
    assert_eq!(s.visible(), vec![1]);
    s.query = TextEdit::new("");
    s.filter = Filter::Images;
    assert_eq!(s.visible(), vec![0]);
    s.filter = Filter::Pinned;
    assert!(s.visible().is_empty());
}
