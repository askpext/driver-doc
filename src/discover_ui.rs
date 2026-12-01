use super::*;
use crate::discover::{Period, Project};
fn mono(value: impl Into<String>, size: f32, tint: u32) -> El {
    label(value, size, 400.0, tint).font(TextStyle::new(size, 400.0).mono())
}
fn link(key: &str, title: &str, url: String, primary: bool) -> El {
    button(key, title, primary, |_| {}).on_press_tx(move |s: &mut State, tx| {
        if let Err(e) = tx.open_url(&url) {
            s.discover.notice = Some(e.to_string());
        }
    })
}
pub(super) fn view(s: &State) -> El {
    let d = &s.discover;
    let mut page = sheet("discover-page")
        .w_full()
        .max_w(1100.0)
        .max_h(800.0)
        .padding(24.0)
        .gap(14.0)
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
                        .child(label("A little ahead of the curve.", 28.0, 400.0, INK))
                        .child(label(d.freshness(), 11.0, 400.0, MUTED)),
                )
                .child(
                    icon_button(
                        "discover-refresh",
                        "Refresh GitHub Trending",
                        &icons::REFRESH,
                        |s| {
                            if let Some(w) = s.waker.clone() {
                                let period = s.discover.period;
                                s.discover.load(period, true, w);
                            }
                        },
                    )
                    .disabled(d.loading),
                ),
        );
    let mut tabs = row().w_full().gap(8.0).center_y();
    for period in [Period::Daily, Period::Weekly, Period::Monthly] {
        tabs = tabs.child(
            button(
                &format!("discover-{}", period.key()),
                period.label(),
                d.period == period,
                move |s| {
                    if let Some(w) = s.waker.clone() {
                        s.discover.load(period, false, w);
                    } else {
                        s.discover.period = period;
                    }
                },
            )
            .disabled(d.loading),
        );
    }
    page = page.child(tabs.child(spacer()).child(link(
        "discover-source",
        "GitHub Trending ↗",
        d.period.source(),
        false,
    )));
    if let Some(notice) = &d.notice {
        page = page.child(label(notice, 11.0, 400.0, ACCENT).w_full().wrap());
    }
    let mut grid = col()
        .key("discover-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    let count = d.snapshot.as_ref().map_or(0, |s| s.projects.len());
    if count == 0 {
        grid = grid.child(
            col()
                .key("discover-empty")
                .w_full()
                .h(260.0)
                .center()
                .gap(16.0)
                .child(mono("    .     +\n  --( o )--\n    +     .", 18.0, ACCENT))
                .child(label(
                    if d.loading {
                        "Finding the signal…"
                    } else {
                        "Your next rabbit hole."
                    },
                    21.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    if d.notice.is_some() {
                        "Refresh to try again, or visit GitHub Trending."
                    } else {
                        "Public repositories. No account needed."
                    },
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        grid = grid.child(
            col()
                .key("discover-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    count.div_ceil(2),
                    240.0,
                    |s, row| format!("discover-row-{}-{}", s.discover.period.key(), row).into(),
                    |s, index| {
                        let mut strip = row().w_full().h(240.0).center_y().gap(12.0);
                        for column in 0..2 {
                            let rank = index * 2 + column;
                            strip = strip.child(
                                if let Some(p) = s
                                    .discover
                                    .snapshot
                                    .as_ref()
                                    .and_then(|s| s.projects.get(rank))
                                {
                                    card(p, rank, s.discover.period)
                                } else {
                                    el().w(0.0).grow(1.0)
                                },
                            );
                        }
                        strip
                    },
                )
                .virtual_overscan(0.5, 0.25),
        );
    }
    page.child(grid).child(label(if d.loading {"Fetching GitHub Trending… cached cards remain available."}else{"GitHub’s ranking · ASCII artwork is decorative · source and releases open in your browser"},10.0,400.0,MUTED).wrap())
}
fn card(p: &Project, rank: usize, period: Period) -> El {
    let tint = [0xAFD1FA, 0xB3DBC2, 0xF6AA93, 0xCDBFF0, 0xEED398, 0xEABCCB][rank % 6];
    let art = [
        "  .--.\n < / >\n  '--'",
        "   /\\\n  /++\\\n /____\\",
        " .----.\n | [] |\n '----'",
        " --+--\n / | \\\n'--+--'",
        "  ___\n /_ /\\\n \\_\\/",
        " . + .\n + o +\n . + .",
    ][rank % 6];
    let (owner, name) = p.repo.split_once('/').unwrap_or(("", p.repo.as_str()));
    col()
        .key(format!("discover-card-{rank}"))
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h(228.0)
        .padding(16.0)
        .gap(8.0)
        .radius(19.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(0.045))
        .border(1.0, Color::WHITE.alpha(0.11))
        .hover(Color::WHITE.alpha(0.075))
        .child(
            row()
                .w_full()
                .h(34.0)
                .center_y()
                .gap(10.0)
                .child(mono(format!("{:02} /", rank + 1), 17.0, tint))
                .child(
                    label(owner, 11.0, 400.0, MUTED)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(mono(art, 8.0, tint)),
        )
        .child(
            label(name, 20.0, 500.0, INK)
                .w_full()
                .truncate()
                .help(&p.repo),
        )
        .child(
            label(
                if p.description.is_empty() {
                    "No description provided."
                } else {
                    &p.description
                },
                11.0,
                400.0,
                MUTED,
            )
            .w_full()
            .h(32.0)
            .wrap()
            .max_lines(2)
            .help(&p.description),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    mono(
                        if p.language.is_empty() {
                            "—"
                        } else {
                            &p.language
                        },
                        10.0,
                        tint,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
                )
                .child(mono(
                    p.stars
                        .map_or_else(|| "stars —".into(), |n| format!("* {n}")),
                    10.0,
                    INK,
                ))
                .child(mono(
                    p.gained
                        .map_or_else(String::new, |n| format!("+{n} {}", period.unit())),
                    9.0,
                    tint,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(link(
                    &format!("discover-open-{rank}"),
                    "View project ↗",
                    p.url(),
                    true,
                ))
                .child(link(
                    &format!("discover-releases-{rank}"),
                    "Releases",
                    format!("{}/releases", p.url()),
                    false,
                )),
        )
}
