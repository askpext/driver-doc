use super::*;
use crate::storage::{self, Drive, Kind, Report, Tab, display_path};
use rune::TextEdit;
use std::path::{Path, PathBuf};

const PALETTE: [u32; 8] = [
    0xAFD1FA, 0xCDBFF0, 0xA9DFCF, 0xFFD1B8, 0xEED398, 0xEABCCB, 0x97C7DA, 0xC4D4A7,
];
fn size(bytes: u64) -> String {
    let mut amount = bytes as f64;
    let mut unit = 0;
    let units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];
    while amount >= 1024.0 && unit < units.len() - 1 {
        amount /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{amount:.1} {}", units[unit])
    }
}
fn mono(value: impl Into<String>, size: f32, tint: u32) -> El {
    label(value, size, 400.0, tint).font(TextStyle::new(size, 400.0).mono())
}
fn start(s: &mut State, path: PathBuf) {
    if let Some(waker) = s.waker.clone() {
        s.storage.start(path, waker);
    }
}
fn pixels(key: &str, weights: &[u64], colors: &[u32], rows: usize) -> El {
    let counts = storage::pool_counts(weights, 48 * rows);
    let mut cells = Vec::with_capacity(48 * rows);
    for (i, count) in counts.into_iter().enumerate() {
        cells.extend(std::iter::repeat_n(colors[i], count));
    }
    el().key(key)
        .w_full()
        .h(rows as f32 * 8.0)
        .role("image")
        .label("Storage block map; block areas approximate the sizes listed below")
        .shape_with(move |[width, height], _| {
            let (xstep, ystep) = (width / 48.0, height / rows as f32);
            let mut shape = Shape::new();
            for index in 0..48 * rows {
                let tint = cells.get(index).copied().unwrap_or(MUTED);
                let alpha = if cells.get(index).is_some() {
                    0.78
                } else {
                    0.09
                };
                shape = shape.rounded_rect(
                    [
                        index as f32 % 48.0 * xstep + 1.0,
                        (index / 48) as f32 * ystep + 1.0,
                        (xstep - 2.0).max(1.0),
                        (ystep - 2.0).max(1.0),
                    ],
                    0.7,
                    c(tint).alpha(alpha),
                );
            }
            shape
        })
}
fn notice(mut panel: El, s: &State) -> El {
    if let Some(notice) = &s.storage.notice {
        panel = panel.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    label(notice, 12.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(button("dismiss-storage-notice", "Dismiss", false, |s| {
                    s.storage.notice = None
                })),
        );
    }
    panel
}
pub(super) fn view(s: &State) -> El {
    if s.storage.scanning {
        return scanning(s);
    }
    if let Some(report) = &s.storage.report {
        return report_view(s, report);
    }
    drives(s)
}
fn drives(s: &State) -> El {
    let storage = &s.storage;
    let mut panel = sheet("storage-page")
        .w_full()
        .max_w(1080.0)
        .max_h(760.0)
        .gap(18.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(5.0)
                        .child(label("Your storage, mapped.", 28.0, 400.0, INK))
                        .child(label(
                            "Choose a drive or folder. See where the space goes.",
                            11.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(icon_button(
                    "refresh-drives",
                    "Refresh drives",
                    &icons::REFRESH,
                    |s| {
                        if let Some(waker) = s.waker.clone() {
                            s.storage.load_drives(waker);
                        }
                    },
                )),
        );
    let mut grid = col()
        .key("storage-drives")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .gap(14.0)
        .scroll(ScrollSpec::default());
    if storage.drives.is_empty() {
        grid = grid.child(
            col()
                .w_full()
                .grow(1.0)
                .center()
                .gap(8.0)
                .child(icon(&icons::STORAGE, 44.0).color(c(0xAFD1FA)))
                .child(label(
                    if storage.loading {
                        "Reading your drives…"
                    } else {
                        "Scan a folder to get started."
                    },
                    18.0,
                    400.0,
                    INK,
                )),
        );
    }
    for (pair_index, pair) in storage.drives.chunks(2).enumerate() {
        let mut tiles = row().w_full().gap(14.0);
        for (index, drive) in pair.iter().enumerate() {
            tiles = tiles.child(drive_card(drive, PALETTE[(pair_index * 2 + index) % 8]));
        }
        if pair.len() == 1 {
            tiles = tiles.child(el().grow(1.0).min_w(0.0));
        }
        grid = grid.child(tiles);
    }
    panel=panel.child(grid)
        .child(row().w_full().gap(10.0).center_y()
            .child(row().grow(1.0).min_w(0.0).h(40.0).px(12.0).gap(10.0).center_y().radius(11.0).fill(Color::WHITE.alpha(0.06))
                .child(icon(&icons::FOLDER,17.0).color(c(MUTED)))
                .child(text_input(&storage.path,TextStyle::new(12.0,400.0)).key("storage-path").label("Folder to analyze")
                    .placeholder("Or enter a folder path…",c(MUTED)).color(c(INK)).grow(1.0).min_w(0.0)
                    .on_edit(|s:&mut State|&mut s.storage.path)))
            .child(button("scan-storage-path","Analyze folder",false,|s|{
                let path=s.storage.path.text.trim().trim_matches('"').to_owned();
                if path.is_empty(){s.storage.notice=Some("Enter a folder path first.".into());}else{start(s,PathBuf::from(path));}
            })))
        .child(label("Read-only. Scans run only when you ask; network and optical drives are not probed automatically.",11.0,400.0,MUTED).wrap());
    notice(panel, s)
}
fn drive_card(drive: &Drive, tint: u32) -> El {
    let path = drive.root.clone();
    let used = drive.used();
    col()
        .key(format!("drive-{}", display_path(&drive.root)))
        .role("button")
        .label(format!("Analyze {}", display_path(&drive.root)))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(205.0)
        .padding(18.0)
        .gap(12.0)
        .radius(21.0)
        .fill(c(tint).alpha(0.065))
        .border(1.0, c(tint).alpha(0.16))
        .hover(Color::WHITE.alpha(0.09))
        .hover_border(c(tint).alpha(0.45))
        .hover_motion(Spring::new(0.20, 0.0), Spring::new(0.30, 0.0))
        .press_scale(0.99)
        .on_press(move |s: &mut State| start(s, path.clone()))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(icon(&icons::STORAGE, 28.0).color(c(tint)))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(4.0)
                        .child(label(&drive.name, 15.0, 500.0, INK).truncate())
                        .child(mono(display_path(&drive.root), 11.0, MUTED)),
                )
                .child(label("Analyze →", 11.0, 500.0, tint)),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(label(size(used), 29.0, 400.0, INK))
                .child(label("used", 11.0, 400.0, MUTED))
                .child(spacer())
                .child(mono(format!("{} total", size(drive.total)), 10.0, MUTED)),
        )
        .child(pixels(
            &format!("drive-pool-{}", display_path(&drive.root)),
            &[used, drive.free],
            &[tint, 0x34414B],
            5,
        ).help("Tinted blocks are used volume space; dim blocks are free volume space. Analyze the drive for a separate file-size breakdown."))
        .child(
            row()
                .w_full()
                .center_y()
                .child(label(
                    format!("{} free", size(drive.free)),
                    11.0,
                    450.0,
                    tint,
                ))
                .child(spacer())
                .child(label(
                    if drive.available < drive.free {
                        format!("{} available to you", size(drive.available))
                    } else {
                        "Click to map files".into()
                    },
                    10.0,
                    400.0,
                    MUTED,
                )),
        )
}
fn scanning(s: &State) -> El {
    let p = &s.storage.progress;
    let root = s
        .storage
        .scan_root
        .as_ref()
        .map(|p| display_path(p))
        .unwrap_or_default();
    let panel=sheet("storage-page").w_full().max_w(1080.0).max_h(760.0).gap(20.0)
        .child(row().w_full().gap(14.0).center_y()
            .child(icon(&icons::STORAGE,31.0).color(c(0xAFD1FA)))
            .child(col().grow(1.0).min_w(0.0).gap(6.0).child(label("Mapping your files.",28.0,400.0,INK))
                .child(mono(root,11.0,MUTED).truncate()))
            .child(button("cancel-storage-scan",if s.storage.cancelling(){"Stopping…"}else{"Cancel scan"},false,|s|s.storage.cancel())))
        .child(col().grow(1.0).min_h(0.0).w_full().center().gap(24.0)
            .child(icon(&icons::LAYERS,52.0).color(c(0xAFD1FA)))
            .child(label(size(p.bytes),44.0,400.0,INK))
            .child(mono(format!("{} files  //  {} folders visited",p.files,p.folders),12.0,MUTED))
            .child(label("Reading file metadata. Your files stay exactly where they are.",12.0,400.0,MUTED).wrap()))
        .child(line()).child(label(format!("{} unreadable · {} links / offline items skipped · {} folder limits reached. Cancel keeps the partial map.",p.unreadable,p.skipped,p.limited),11.0,400.0,MUTED).wrap());
    notice(panel, s)
}
fn report_view(s: &State, report: &Report) -> El {
    let node = &report.directories[s.storage.node];
    let total = node.bytes;
    let all_children = report.children(s.storage.node, "");
    let mut weights = Vec::new();
    let mut colors = Vec::new();
    for &index in all_children.iter().take(8) {
        weights.push(report.directories[index].bytes);
        colors.push(PALETTE[index % 8]);
    }
    let other = all_children.iter().skip(8).fold(0u64, |sum, &i| {
        sum.saturating_add(report.directories[i].bytes)
    });
    if other > 0 {
        weights.push(other);
        colors.push(0x8496A5);
    }
    if node.direct_bytes > 0 {
        weights.push(node.direct_bytes);
        colors.push(INK);
    }
    if s.storage.tab == Tab::Types {
        weights.clear();
        colors.clear();
        let mut kinds = Kind::ALL.to_vec();
        kinds.sort_by_key(|&k| std::cmp::Reverse(report.types[k as usize].bytes));
        for kind in kinds {
            weights.push(report.types[kind as usize].bytes);
            colors.push(PALETTE[kind as usize]);
        }
    }
    let mut panel=sheet("storage-page").w_full().max_w(1080.0).max_h(760.0).gap(12.0)
        .child(row().w_full().gap(10.0).center_y()
            .child(icon_button("storage-up",if node.parent.is_some(){"Parent folder"}else{"Drives"},&icons::BACK,|s|s.storage.back()))
            .child(col().grow(1.0).min_w(0.0).gap(4.0)
                .child(label(node.name(),25.0,450.0,INK).truncate())
                .child(mono(display_path(&node.path),10.0,MUTED).truncate()))
            .child(button("storage-rescan","Scan again",false,|s|{
                let root=s.storage.report.as_ref().map(|r|r.directories[0].path.clone());if let Some(root)=root{start(s,root);}
            }))
            .child(icon_button("open-storage-folder","Open folder in Explorer",&icons::FOLDER,|_|{} )
                .on_press_tx(|s:&mut State,tx|{
                    if let Some(report)=&s.storage.report {let path=display_path(&report.directories[s.storage.node].path);
                        if let Err(e)=tx.open_path(path){s.storage.notice=Some(e.to_string());}}
                })))
        .child(row().w_full().gap(14.0).center_y()
            .child(label(size(total),34.0,400.0,INK)).child(label("file sizes",11.0,400.0,MUTED))
            .child(spacer()).child(mono(format!("{} files · {} folders here",node.files,node.children.len()),11.0,MUTED))
            .child(label(if report.partial(){"Partial scan"}else{"Scan complete"},11.0,500.0,if report.partial(){ACCENT}else{GREEN})))
        .child(col().key(format!("storage-map-{}-{:?}",s.storage.node,s.storage.tab)).w_full().gap(7.0)
            .transition(Transition::offset(0.0,5.0)).transition_motion(Spring::new(0.30,0.0),Spring::new(0.20,0.0))
            .child(row().w_full().center_y().child(eyebrow(if s.storage.tab==Tab::Types{"STORAGE POOL · FILE TYPES"}else{"STORAGE POOL · FOLDER MAP"},MUTED)).child(spacer())
                .child(mono(format!("1 block ≈ {}",size(total.div_ceil(480))),9.0,MUTED)))
            .child(pixels("storage-pool",&weights,&colors,10).help(if s.storage.tab==Tab::Types{
                "Colors match the file-type rows. This is a whole-scan breakdown of logical file sizes."
            }else{
                "Colored blocks represent the eight largest subfolders. Gray groups smaller folders; ivory is files directly in this folder. Areas approximate logical file sizes."
            })))
        .child(row().w_full().gap(8.0).center_y()
            .child(button("storage-tab-folders","Folders",s.storage.tab==Tab::Folders,|s|{s.storage.tab=Tab::Folders;s.storage.query=TextEdit::new("");}))
            .child(button("storage-tab-types","File types",s.storage.tab==Tab::Types,|s|{s.storage.node=0;s.storage.tab=Tab::Types;s.storage.query=TextEdit::new("");}))
            .child(button("storage-tab-files","Largest files",s.storage.tab==Tab::Files,|s|{s.storage.node=0;s.storage.tab=Tab::Files;s.storage.query=TextEdit::new("");}))
            .child(spacer())
            .child(text_input(&s.storage.query,TextStyle::new(11.0,400.0)).key("storage-search").label("Filter storage breakdown")
                .placeholder("Filter…",c(MUTED)).color(c(INK)).w(170.0).on_edit(|s:&mut State|&mut s.storage.query)))
        .child(match s.storage.tab {Tab::Folders=>folder_list(s,report),Tab::Types=>type_list(s,report),Tab::Files=>file_list(s,report)})
        .child(line()).child(label(format!("Logical file sizes, not allocated disk usage. {} unreadable · {} links/offline items skipped · {} limits. {} folders retained; {:.1}s.{}",
            report.progress.unreadable,report.progress.skipped,report.progress.limited,report.directories.len(),report.elapsed.as_secs_f64(),
            if report.cancelled{" Cancelled; results are incomplete."}else{""}),10.0,400.0,MUTED).wrap());
    if node.direct_files > 0 && s.storage.tab == Tab::Folders {
        // The aggregate is explicit: the scanner does not retain every filename.
        panel = panel.child(mono(
            format!(
                "Files directly in this folder: {} · {}",
                node.direct_files,
                size(node.direct_bytes)
            ),
            10.0,
            INK,
        ));
    }
    notice(panel, s)
}
fn folder_list(s: &State, report: &Report) -> El {
    let indices = std::rc::Rc::new(report.children(s.storage.node, &s.storage.query.text));
    let keys = indices.clone();
    let mut viewport = col()
        .key("storage-breakdown")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if indices.is_empty() {
        return viewport.child(
            label(
                "No subfolders match. Check File types or Largest files for this scan.",
                12.0,
                400.0,
                MUTED,
            )
            .wrap(),
        );
    }
    viewport = viewport.child(
        col()
            .key("storage-folder-rows")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows::<State>(
                indices.len(),
                55.0,
                move |_, i| format!("storage-folder-{}", keys[i]).into(),
                move |s, i| {
                    let r = s.storage.report.as_ref().unwrap();
                    let index = indices[i];
                    let dir = &r.directories[index];
                    breakdown_row(
                        &dir.name(),
                        format!("{} files", dir.files),
                        dir.bytes,
                        r.directories[s.storage.node].bytes,
                        PALETTE[index % 8],
                        &icons::FOLDER,
                    )
                    .role("button")
                    .label(format!("Explore {}", dir.name()))
                    .focusable(true)
                    .hover(Color::WHITE.alpha(0.07))
                    .on_press(move |s: &mut State| s.storage.open_node(index))
                },
            )
            .virtual_overscan(0.5, 0.25),
    );
    viewport
}
fn breakdown_row(
    name: &str,
    detail: String,
    bytes: u64,
    total: u64,
    tint: u32,
    glyph: &'static Icon,
) -> El {
    let share = if total > 0 {
        (bytes as f64 / total as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    row()
        .w_full()
        .h(55.0)
        .px(10.0)
        .gap(12.0)
        .center_y()
        .radius(10.0)
        .child(
            el().size(31.0, 31.0)
                .radius(10.0)
                .center()
                .fill(c(tint).alpha(0.10))
                .child(icon(glyph, 17.0).color(c(tint))),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(label(name, 12.0, 500.0, INK).truncate())
                .child(label(detail, 10.0, 400.0, MUTED).truncate()),
        )
        .child(
            el().w(110.0)
                .h(3.0)
                .radius(2.0)
                .fill(Color::WHITE.alpha(0.06))
                .child(
                    el().h_full()
                        .w_frac(share as f32)
                        .radius(2.0)
                        .fill(c(tint).alpha(0.80)),
                ),
        )
        .child(mono(size(bytes), 11.0, tint).w(90.0))
        .child(mono(format!("{:.1}%", share * 100.0), 10.0, MUTED).w(48.0))
}
fn type_list(s: &State, report: &Report) -> El {
    let query = s.storage.query.text.trim().to_lowercase();
    let mut kinds = Kind::ALL.to_vec();
    kinds.sort_by_key(|&k| std::cmp::Reverse(report.types[k as usize].bytes));
    let mut list = col()
        .key("storage-breakdown")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(mono("FILE TYPES · WHOLE SCAN", 9.0, MUTED).py(6.0));
    for kind in kinds {
        let totals = report.types[kind as usize];
        if totals.files == 0 || !kind.name().to_lowercase().contains(&query) {
            continue;
        }
        list = list.child(breakdown_row(
            kind.name(),
            format!("{} files", totals.files),
            totals.bytes,
            report.progress.bytes,
            PALETTE[kind as usize],
            &icons::LAYERS,
        ));
    }
    list
}
fn file_list(s: &State, report: &Report) -> El {
    let query = s.storage.query.text.trim().to_lowercase();
    let indices = std::rc::Rc::new(
        report
            .largest
            .iter()
            .enumerate()
            .filter(|(_, f)| {
                query.is_empty() || display_path(&f.path).to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>(),
    );
    let keys = indices.clone();
    col()
        .key("storage-breakdown")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            mono(
                format!(
                    "LARGEST {} FILES FOUND · WHOLE SCAN · CLICK TO REVEAL",
                    report.largest.len()
                ),
                9.0,
                MUTED,
            )
            .py(6.0),
        )
        .child(
            col()
                .key("storage-file-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    indices.len(),
                    55.0,
                    move |_, i| format!("storage-file-{}", keys[i]).into(),
                    move |s, i| {
                        let r = s.storage.report.as_ref().unwrap();
                        let file = &r.largest[indices[i]];
                        let path = file.path.clone();
                        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
                        breakdown_row(
                            &name,
                            display_path(file.path.parent().unwrap_or(Path::new(""))),
                            file.bytes,
                            r.progress.bytes,
                            PALETTE[file.kind as usize],
                            &icons::LAYERS,
                        )
                        .role("button")
                        .label(format!("Reveal {name} in Explorer"))
                        .focusable(true)
                        .hover(Color::WHITE.alpha(0.07))
                        .on_press_tx(move |s: &mut State, tx| {
                            if let Err(e) = tx.reveal_path(display_path(&path)) {
                                s.storage.notice = Some(e.to_string());
                            }
                        })
                    },
                )
                .virtual_overscan(0.5, 0.25),
        )
}
