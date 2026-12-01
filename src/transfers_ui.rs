use super::*;
use crate::{
    file_ops::{Action, Pending, Plan},
    transfers::{Status, Transfer},
};
fn bytes(value: u64) -> String {
    let mut n = value as f64;
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut i = 0;
    while n >= 1024.0 && i < 4 {
        n /= 1024.0;
        i += 1;
    }
    format!("{n:.1} {}", units[i])
}
pub fn view(s: &State) -> El {
    let ops = &s.files.operations;
    let mut page = sheet("transfers-page")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .gap(5.0)
                        .child(label("On the move.", 30.0, 400.0, INK))
                        .child(label(
                            format!(
                                "{} running · {} queued",
                                usize::from(ops.active.is_some()),
                                ops.queued_count()
                            ),
                            12.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(button("transfers-files", "Open Files", false, |s| {
                    s.switch_section(Section::Files)
                }))
                .child(button("transfers-dismiss", "Clear finished", false, |s| {
                    s.files.operations.dismiss_finished();
                    if !s.files.operations.show_transfers() {
                        s.switch_section(Section::Files);
                    }
                })),
        );
    if let Some(Pending::Conflict(plan)) = &ops.pending {
        page = page.child(
            col()
                .key("transfers-conflict")
                .w_full()
                .padding(14.0)
                .gap(8.0)
                .radius(15.0)
                .fill(Color::WHITE.alpha(0.075))
                .child(label(
                    format!(
                        "{} names already exist",
                        plan.collisions.iter().filter(|&&x| x).count()
                    ),
                    14.0,
                    500.0,
                    INK,
                ))
                .child(label(
                    "Keep both makes separate copies. Existing files stay untouched.",
                    11.0,
                    400.0,
                    MUTED,
                ))
                .child(comparisons(plan))
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(button("transfers-keep-both", "Keep both", true, |s| {
                            if let Some(w) = s.waker.clone() {
                                s.files.operations.resolve(false, w);
                            }
                        }))
                        .child(button("transfers-skip", "Skip existing", false, |s| {
                            if let Some(w) = s.waker.clone() {
                                s.files.operations.resolve(true, w);
                            }
                        }))
                        .child(button(
                            "transfers-conflict-cancel",
                            "Cancel paste",
                            false,
                            |s| s.files.operations.pending = None,
                        )),
                ),
        );
    }
    if ops.preparing {
        page = page.child(
            label("Checking your next transfer…", 11.0, 400.0, MUTED).key("transfers-preparing"),
        );
    }
    if let Some(message) = &ops.message {
        page = page.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(message, 11.0, 400.0, MUTED)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(icon_button(
                    "transfers-message-dismiss",
                    "Dismiss message",
                    &icons::CHECK,
                    |s| s.files.operations.message = None,
                )),
        );
    }
    let mut list = col()
        .key("transfers-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .scroll(ScrollSpec::default());
    if ops.transfers.is_empty() {
        list = list.child(
            col()
                .key("transfers-empty")
                .w_full()
                .h(200.0)
                .center()
                .gap(12.0)
                .child(icon(&icons::TRANSFERS, 42.0).color(c(MUTED)))
                .child(label("Your next transfer lives here.", 19.0, 400.0, INK))
                .child(label(
                    "Copy or cut in Files, then paste into a destination folder.",
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
    }
    for t in ops
        .transfers
        .iter()
        .filter(|t| matches!(t.status, Status::Running | Status::Queued))
        .chain(
            ops.transfers
                .iter()
                .rev()
                .filter(|t| !matches!(t.status, Status::Running | Status::Queued)),
        )
    {
        list = list.child(card(s, t));
    }
    page.child(list).child(label("One transfer at a time · cancelling keeps completed changes · recent receipts stay for this session",10.0,400.0,MUTED).wrap())
}
pub(super) fn comparisons(plan: &Plan) -> El {
    let mut list = col()
        .key("transfer-comparisons")
        .w_full()
        .max_h(104.0)
        .gap(6.0)
        .scroll(ScrollSpec::default());
    for (i, item) in plan.comparisons.iter().enumerate() {
        list = list.child(
            col()
                .key(format!("transfer-comparison-{i}"))
                .w_full()
                .gap(3.0)
                .child(label(&item.name, 11.0, 500.0, INK).truncate())
                .child(
                    label(
                        format!("Incoming: {}\nExisting: {}", item.source, item.destination),
                        10.0,
                        400.0,
                        MUTED,
                    )
                    .wrap(),
                ),
        );
    }
    if plan.collisions.iter().filter(|&&c| c).count() > 32 {
        list = list.child(label(
            "Showing metadata for the first 32 conflicts.",
            10.0,
            400.0,
            MUTED,
        ));
    }
    list
}
fn card(s: &State, t: &Transfer) -> El {
    let id = t.id;
    let running = t.status == Status::Running;
    let caption = match t.status {
        Status::Queued => "Queued",
        Status::Running => t.job.action.title(),
        Status::Complete => "Complete",
        Status::Failed => "Needs attention",
        Status::Cancelled => "Cancelled",
    };
    let color = match t.status {
        Status::Complete => GREEN,
        Status::Failed => ACCENT,
        _ => MUTED,
    };
    let mut header = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            icon(
                if t.job.action == Action::Move {
                    &icons::TRANSFERS
                } else {
                    &icons::COPY
                },
                23.0,
            )
            .color(c(color)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(label(t.title(), 16.0, 500.0, INK).truncate())
                .child(
                    label(
                        t.job
                            .destination
                            .as_ref()
                            .map(|p| crate::storage::display_path(p))
                            .unwrap_or_else(|| "Recycle Bin".into()),
                        10.0,
                        400.0,
                        MUTED,
                    )
                    .truncate(),
                ),
        )
        .child(label(caption, 11.0, 500.0, color));
    if matches!(t.status, Status::Running | Status::Queued) {
        header = header.child(button(
            &format!("transfer-cancel-{id}"),
            if running && s.files.operations.cancelling() {
                "Stopping…"
            } else {
                "Cancel"
            },
            false,
            move |s| s.files.operations.cancel_transfer(id),
        ));
    }
    if matches!(t.status, Status::Failed | Status::Cancelled) && t.job.action != Action::Recycle {
        header = header.child(button(
            &format!("transfer-retry-{id}"),
            "Retry unfinished",
            false,
            move |s| {
                if let Some(w) = s.waker.clone() {
                    s.files.operations.retry(id, w);
                }
            },
        ));
    }
    let mut card = col()
        .key(format!("transfer-{id}"))
        .w_full()
        .padding(18.0)
        .gap(10.0)
        .radius(18.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(0.055))
        .border(1.0, Color::WHITE.alpha(0.10))
        .child(header);
    if running {
        let p = &t.progress;
        let fraction = match (p.bytes_done, p.bytes_total) {
            (Some(done), Some(total)) if total > 0 => Some(done as f64 / total as f64),
            _ => {
                if p.total > 0 {
                    Some(p.done as f64 / p.total as f64)
                } else {
                    None
                }
            }
        };
        let mut bar = el()
            .key(format!("transfer-bar-{id}"))
            .w_full()
            .h(4.0)
            .radius(2.0)
            .fill(Color::WHITE.alpha(0.08));
        if let Some(f) = fraction {
            bar = bar.child(
                el().w_frac(f.clamp(0.0, 1.0) as f32)
                    .h_full()
                    .fill(c(ACCENT))
                    .radius(2.0),
            );
        }
        card = card
            .child(bar)
            .child(
                row()
                    .w_full()
                    .gap(12.0)
                    .center_y()
                    .child(
                        label(
                            match (p.bytes_done, p.bytes_total) {
                                (Some(done), Some(total)) => {
                                    format!("{} / {}", bytes(done), bytes(total))
                                }
                                _ => "Waiting for byte counts…".into(),
                            },
                            12.0,
                            400.0,
                            INK,
                        )
                        .grow(1.0),
                    )
                    .child(label(
                        t.meter
                            .speed
                            .map_or_else(|| "Speed —".into(), |v| format!("{}/s", bytes(v as u64))),
                        12.0,
                        400.0,
                        INK,
                    ))
                    .child(label(
                        t.meter.eta.map_or_else(
                            || "ETA —".into(),
                            |v| {
                                if v < 60 {
                                    format!("~{v}s left")
                                } else {
                                    format!("~{}m left", v.div_ceil(60))
                                }
                            },
                        ),
                        11.0,
                        400.0,
                        MUTED,
                    )),
            )
            .child(
                text(t.meter.chart())
                    .font(TextStyle::new(14.0, 400.0).mono())
                    .color(c(GREEN))
                    .key(format!("transfer-chart-{id}")),
            )
            .child(
                label(&p.current, 10.0, 400.0, MUTED)
                    .w_full()
                    .truncate()
                    .help(&p.current),
            );
        if let (Some(done), Some(total)) = (p.items_done, p.items_total) {
            card = card.child(label(
                format!("{done} of {total} items · speed and ETA are estimates"),
                10.0,
                400.0,
                MUTED,
            ));
        }
    }
    if let Some(outcome) = &t.outcome {
        card = card.child(label(
            format!(
                "{} top-level items completed · {} skipped",
                outcome.completed, outcome.skipped
            ),
            10.0,
            400.0,
            MUTED,
        ));
        if let Some(error) = &outcome.error {
            card = card.child(label(error, 11.0, 400.0, ACCENT).w_full().wrap());
        }
        if !outcome.failures.is_empty() {
            let mut failures = col()
                .key(format!("transfer-failures-{id}"))
                .w_full()
                .max_h(100.0)
                .gap(6.0)
                .scroll(ScrollSpec::default());
            for f in &outcome.failures {
                failures = failures.child(
                    label(
                        format!(
                            "{}\n{}",
                            f.path
                                .as_ref()
                                .map(|p| crate::storage::display_path(p))
                                .unwrap_or_else(|| "Windows operation".into()),
                            f.message
                        ),
                        10.0,
                        400.0,
                        ACCENT,
                    )
                    .w_full()
                    .wrap(),
                );
            }
            card = card.child(failures);
        }
        if matches!(t.status, Status::Failed | Status::Cancelled) {
            card=card.child(label("Retry rechecks unfinished source items. Partially copied folders can create additional copies.",10.0,400.0,MUTED).wrap());
        }
    }
    card
}
