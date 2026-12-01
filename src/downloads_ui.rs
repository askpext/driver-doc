use super::*;
use crate::downloads::{Job, Status};
fn size(n: u64) -> String {
    let mut value = n as f64;
    let mut i = 0;
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    while value >= 1024.0 && i < 4 {
        value /= 1024.0;
        i += 1;
    }
    format!("{value:.1} {}", units[i])
}
pub(super) fn view(s: &State) -> El {
    let d = &s.downloads;
    let mut page = sheet("downloads-page")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(5.0)
                        .child(label("A link. Then it’s yours.", 29.0, 400.0, INK))
                        .child(label(
                            format!(
                                "{} active · {} queued",
                                d.jobs.iter().filter(|j| j.status.active()).count(),
                                d.jobs.iter().filter(|j| j.status == Status::Queued).count()
                            ),
                            11.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(button("downloads-clear", "Clear finished", false, |s| {
                    s.downloads.clear()
                })),
        )
        .child(
            row()
                .w_full()
                .h(46.0)
                .gap(8.0)
                .center_y()
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .px(12.0)
                        .gap(9.0)
                        .center_y()
                        .radius(12.0)
                        .fill(Color::WHITE.alpha(0.07))
                        .border(1.0, Color::WHITE.alpha(0.10))
                        .child(icon(&icons::DOWNLOAD, 18.0).color(c(ACCENT)))
                        .child(
                            text_input(&d.url, TextStyle::new(13.0, 400.0))
                                .single_line()
                                .key("downloads-url")
                                .label("Download file link")
                                .placeholder("Paste a direct file link…   Ctrl+L", c(MUTED))
                                .color(c(INK))
                                .grow(1.0)
                                .min_w(0.0)
                                .on_edit(|s: &mut State| &mut s.downloads.url)
                                .on_submit(|s: &mut State, _| {
                                    if s.downloads.loaded {
                                        s.downloads.add();
                                    }
                                }),
                        ),
                )
                .child(
                    button("downloads-add", "Download", true, |s| {
                        if s.downloads.loaded {
                            s.downloads.add();
                        }
                    })
                    .disabled(!d.loaded),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(icon(&icons::FOLDER, 14.0).color(c(MUTED)))
                .child(
                    label(
                        format!(
                            "Save to {}",
                            if d.folder.text.is_empty() {
                                "your Downloads folder".into()
                            } else {
                                crate::storage::display_path(std::path::Path::new(&d.folder.text))
                            }
                        ),
                        10.0,
                        400.0,
                        MUTED,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
                )
                .child(button("downloads-folder-change", "Change", false, |s| {
                    s.downloads.changing_folder = !s.downloads.changing_folder
                })),
        );
    if d.changing_folder {
        page = page.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text_input(&d.folder, TextStyle::new(12.0, 400.0))
                        .single_line()
                        .key("downloads-folder")
                        .label("Download destination folder")
                        .placeholder("An existing folder path", c(MUTED))
                        .color(c(INK))
                        .grow(1.0)
                        .min_w(0.0)
                        .h(36.0)
                        .on_edit(|s: &mut State| &mut s.downloads.folder)
                        .on_submit(|s: &mut State, _| s.downloads.changing_folder = false),
                )
                .child(button("downloads-folder-done", "Done", true, |s| {
                    s.downloads.changing_folder = false
                })),
        );
    }
    if let Some(notice) = &d.notice {
        page = page.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(notice, 11.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(icon_button(
                    "downloads-notice-dismiss",
                    "Dismiss",
                    &icons::CHECK,
                    |s| s.downloads.notice = None,
                )),
        );
    }
    let mut grid = col()
        .key("downloads-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if d.jobs.is_empty() {
        grid = grid.child(
            col()
                .key("downloads-empty")
                .w_full()
                .h(240.0)
                .center()
                .gap(12.0)
                .child(icon(&icons::DOWNLOAD, 44.0).color(c(MUTED).alpha(0.55)))
                .child(label(
                    if d.loaded {
                        "Bring a link. We’ll take it from here."
                    } else {
                        "Opening your download queue…"
                    },
                    18.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    "Direct HTTP / HTTPS files · two at a time",
                    11.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        let mut indices: Vec<_> = (0..d.jobs.len()).collect();
        indices.sort_by_key(|&i| match d.jobs[i].status {
            Status::Connecting | Status::Downloading | Status::Pausing | Status::Cancelling => 0,
            Status::Queued => 1,
            Status::Paused | Status::Failed => 2,
            _ => 3,
        });
        let keys = indices.clone();
        grid = grid.child(
            col()
                .key("downloads-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    indices.len().div_ceil(2),
                    196.0,
                    move |s, row| {
                        format!("downloads-row-{}", s.downloads.jobs[keys[row * 2]].id).into()
                    },
                    move |s, index| {
                        let mut strip = row().w_full().h(196.0).gap(12.0).center_y();
                        for column in 0..2 {
                            strip = strip.child(if let Some(i) = indices.get(index * 2 + column) {
                                card(&s.downloads.jobs[*i])
                            } else {
                                el().w(0.0).grow(1.0)
                            });
                        }
                        strip
                    },
                )
                .virtual_overscan(0.5, 0.25),
        );
    }
    page.child(grid).child(label("Partial files stay separate · restored downloads start paused · nothing opens automatically",10.0,400.0,MUTED).wrap())
}
fn card(j: &Job) -> El {
    let id = j.id.clone();
    let pause = id.clone();
    let resume = id.clone();
    let cancel = id.clone();
    let file = j.saved.clone();
    let folder = j.folder.clone();
    let status = match j.status {
        Status::Queued => "Queued",
        Status::Connecting => "Connecting…",
        Status::Downloading => "Downloading",
        Status::Pausing => "Pausing after current network read…",
        Status::Paused => {
            if j.restart_only {
                "Restart required"
            } else {
                "Paused"
            }
        }
        Status::Cancelling => "Cancelling…",
        Status::Cancelled => "Cancelled",
        Status::Complete => "Ready",
        Status::Failed => "Needs attention",
    };
    let mut card = col()
        .key(format!("download-{id}"))
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h(184.0)
        .padding(16.0)
        .gap(9.0)
        .radius(19.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(0.055))
        .border(1.0, Color::WHITE.alpha(0.10))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    icon(
                        if j.status == Status::Complete {
                            &icons::CHECK
                        } else {
                            &icons::DOWNLOAD
                        },
                        23.0,
                    )
                    .color(c(if j.status == Status::Complete {
                        GREEN
                    } else {
                        ACCENT
                    })),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(4.0)
                        .child(label(&j.name, 14.0, 500.0, INK).truncate())
                        .child(label(&j.host, 10.0, 400.0, MUTED).truncate()),
                ),
        );
    let mut bar = el()
        .key(format!("download-progress-{id}"))
        .w_full()
        .h(4.0)
        .radius(2.0)
        .fill(Color::WHITE.alpha(0.09));
    if let Some(total) = j.total.filter(|n| *n > 0) {
        bar = bar.child(
            el().w_frac((j.done as f64 / total as f64).clamp(0.0, 1.0) as f32)
                .h_full()
                .radius(2.0)
                .fill(c(if j.status == Status::Complete {
                    GREEN
                } else {
                    ACCENT
                })),
        );
    }
    card = card
        .child(bar)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(
                        j.total.map_or_else(
                            || size(j.done),
                            |n| format!("{} / {}", size(j.done), size(n)),
                        ),
                        11.0,
                        400.0,
                        INK,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
                )
                .child(label(
                    j.speed
                        .map_or_else(String::new, |v| format!("{}/s", size(v as u64))),
                    10.0,
                    400.0,
                    MUTED,
                ))
                .child(label(
                    j.eta.map_or_else(String::new, |v| {
                        if v < 60 {
                            format!("~{v}s")
                        } else {
                            format!("~{}m", v.div_ceil(60))
                        }
                    }),
                    10.0,
                    400.0,
                    MUTED,
                )),
        )
        .child(
            label(
                j.error.as_deref().unwrap_or(status),
                10.0,
                400.0,
                if j.status == Status::Failed {
                    ACCENT
                } else {
                    MUTED
                },
            )
            .w_full()
            .truncate()
            .help(j.error.as_deref().unwrap_or(status)),
        );
    let mut buttons = row().w_full().gap(8.0).center_y();
    if matches!(
        j.status,
        Status::Downloading | Status::Connecting | Status::Queued
    ) {
        buttons = buttons.child(button(
            &format!("download-pause-{id}"),
            "Pause",
            false,
            move |s| s.downloads.pause(pause.clone()),
        ));
    }
    if matches!(j.status, Status::Paused | Status::Failed) {
        buttons = buttons.child(button(
            &format!("download-resume-{id}"),
            if j.restart_only {
                "Restart"
            } else if j.status == Status::Failed {
                "Retry"
            } else {
                "Resume"
            },
            true,
            move |s| s.downloads.resume(resume.clone()),
        ));
    }
    if !matches!(
        j.status,
        Status::Complete | Status::Cancelled | Status::Cancelling | Status::Pausing
    ) {
        buttons = buttons.child(button(
            &format!("download-cancel-{id}"),
            "Cancel",
            false,
            move |s| s.downloads.cancel(cancel.clone()),
        ));
    }
    if j.status == Status::Complete {
        buttons = buttons
            .child(
                button(&format!("download-open-{id}"), "Open", true, |_| {}).on_press_tx(
                    move |s: &mut State, tx| {
                        if let Some(file) = &file {
                            if let Err(e) = tx.open_path(file) {
                                s.downloads.notice = Some(e.to_string());
                            }
                        }
                    },
                ),
            )
            .child(button(
                &format!("download-files-{id}"),
                "Show in Files",
                false,
                move |s| {
                    if let Some(waker) = s.waker.clone() {
                        s.switch_section(Section::Files);
                        s.files.navigate(folder.clone(), waker);
                    }
                },
            ));
    }
    card.child(buttons)
}
