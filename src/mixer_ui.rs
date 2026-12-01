use super::*;
use crate::control::AppAudio;
pub(super) fn view(s: &State) -> El {
    let snapshot = s.control.snapshot.as_ref();
    let apps = snapshot.map(|s| s.mixer.as_slice()).unwrap_or_default();
    let current = snapshot.and_then(|s| s.audio.as_ref());
    let mut page = col()
        .key("mixer-view")
        .w_full()
        .gap(14.0)
        .transition(motion())
        .transition_motion(Spring::new(0.4, 0.02), Spring::new(0.22, 0.0))
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .gap(4.0)
                        .child(label("App audio.", 23.0, 400.0, INK))
                        .child(label(
                            "Active apps on your current output.",
                            11.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(button("mixer-close", "Back", false, |s| {
                    s.control.set_mixer(false)
                })),
        )
        .child(
            col()
                .key("mixer-master")
                .w_full()
                .padding(16.0)
                .gap(8.0)
                .radius(18.0)
                .fill(Color::WHITE.alpha(0.055))
                .border(1.0, Color::WHITE.alpha(0.10))
                .child(
                    row()
                        .w_full()
                        .gap(12.0)
                        .center_y()
                        .child(icon(&icons::VOLUME, 20.0).color(c(ACCENT)))
                        .child(label("Master", 12.0, 500.0, INK))
                        .child(slider(s, false).grow(1.0).w(0.0).min_w(80.0))
                        .child(
                            label(
                                s.control
                                    .volume()
                                    .map_or_else(|| "—".into(), |v| v.to_string()),
                                16.0,
                                400.0,
                                INK,
                            )
                            .w(34.0),
                        )
                        .child(
                            icon_button(
                                "mixer-master-mute",
                                if current.is_some_and(|a| a.muted) {
                                    "Unmute output"
                                } else {
                                    "Mute output"
                                },
                                if current.is_some_and(|a| a.muted) {
                                    &icons::MUTE
                                } else {
                                    &icons::VOLUME
                                },
                                |s| {
                                    if let Some(a) =
                                        s.control.snapshot.as_ref().and_then(|s| s.audio.as_ref())
                                    {
                                        s.control.apply(Action::Mute {
                                            device: a.id.clone(),
                                            muted: !a.muted,
                                        });
                                    }
                                },
                            )
                            .disabled(current.is_none() || s.control.pending.is_some()),
                        ),
                )
                .child(
                    label(
                        current
                            .map(|a| a.name.as_str())
                            .unwrap_or("Output unavailable"),
                        10.0,
                        400.0,
                        MUTED,
                    )
                    .truncate(),
                ),
        );
    if let Some(error) = snapshot.and_then(|s| s.mixer_error.as_deref()) {
        page = page.child(label(error, 11.0, 400.0, ACCENT).wrap());
    }
    if apps.is_empty() {
        page = page.child(
            col()
                .key("mixer-empty")
                .w_full()
                .h(210.0)
                .center()
                .gap(12.0)
                .child(icon(&icons::SOUND, 40.0).color(c(MUTED).alpha(0.5)))
                .child(label(
                    if snapshot.is_some_and(|s| s.mixer_error.is_some()) {
                        "App audio is unavailable."
                    } else {
                        "Play something. It’ll appear here."
                    },
                    17.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    "Inactive audio sessions stay out of the way.",
                    11.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        let ids: Vec<_> = apps.iter().map(|a| a.id.clone()).collect();
        let keys = ids.clone();
        page = page.child(
            col()
                .key("mixer-apps")
                .w_full()
                .h(326.0)
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .key("mixer-rows")
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows::<State>(
                            ids.len().div_ceil(2),
                            162.0,
                            move |_, row| format!("mixer-row-{}", keys[row * 2]).into(),
                            move |s, index| {
                                let mut strip = row().w_full().h(162.0).gap(12.0).center_y();
                                for column in 0..2 {
                                    let app = ids.get(index * 2 + column).and_then(|id| {
                                        s.control
                                            .snapshot
                                            .as_ref()?
                                            .mixer
                                            .iter()
                                            .find(|a| &a.id == id)
                                    });
                                    strip = strip.child(if let Some(app) = app {
                                        app_card(s, app)
                                    } else {
                                        el().w(0.0).grow(1.0)
                                    });
                                }
                                strip
                            },
                        )
                        .virtual_overscan(0.5, 0.25),
                ),
        );
    }
    if snapshot.is_some_and(|s| s.mixer_limited) {
        page = page.child(label(
            "Some sessions couldn’t be shown. Refresh if an app is missing.",
            10.0,
            400.0,
            ACCENT,
        ));
    }
    page.child(label(
        "Grouped by app · level meters run only while this view is open",
        10.0,
        400.0,
        MUTED,
    ))
}
fn app_card(s: &State, app: &AppAudio) -> El {
    let id = app.id.clone();
    let key = id.clone();
    let target = id.clone();
    let muted = app.muted;
    let volume = s.control.app_volume(&id).unwrap_or(app.volume);
    let glyph = s
        .control
        .app_icons
        .get(&id)
        .map(|p| el().size(30.0, 30.0).pixels_fit(p, SurfaceFit::Fit))
        .unwrap_or_else(|| {
            el().size(30.0, 30.0)
                .center()
                .child(icon(icons::application(&app.name), 23.0).color(c(ACCENT)))
        });
    let card = col()
        .key(format!("mixer-card-{id}"))
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h(150.0)
        .padding(16.0)
        .gap(8.0)
        .radius(19.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(0.055))
        .border(1.0, Color::WHITE.alpha(0.10))
        .child(
            row()
                .w_full()
                .gap(9.0)
                .center_y()
                .child(glyph)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(3.0)
                        .child(label(&app.name, 14.0, 500.0, INK).truncate())
                        .child(label(
                            if app.mixed {
                                "Mixed session levels"
                            } else if app.muted {
                                "Muted"
                            } else {
                                "Playing audio"
                            },
                            10.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(
                    icon_button(
                        &format!("mixer-mute-{id}"),
                        if muted { "Unmute app" } else { "Mute app" },
                        if muted { &icons::MUTE } else { &icons::VOLUME },
                        move |s| {
                            if let Some(a) = s
                                .control
                                .snapshot
                                .as_ref()
                                .and_then(|s| s.mixer.iter().find(|a| a.id == target))
                            {
                                s.control.apply(Action::AppMute {
                                    targets: a.targets.clone(),
                                    muted: !a.muted,
                                });
                            }
                        },
                    )
                    .disabled(s.control.pending.is_some()),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(app_slider(s, app).grow(1.0).w(0.0).min_w(0.0))
                .child(label(volume.to_string(), 23.0, 400.0, INK).w(42.0)),
        );
    // Render the actual last sample; no synthetic pulse or perpetual animation.
    let peak = app.peak;
    let meter_key = format!("mixer-meter-{key}");
    card.child(
        el().key(meter_key)
            .w_full()
            .h(4.0)
            .shape_with(move |[w, h], _| {
                let mut shape =
                    Shape::new().rounded_rect([0.0, 0.0, w, h], 2.0, Color::WHITE.alpha(0.08));
                if let Some(peak) = peak {
                    shape = shape.rounded_rect(
                        [0.0, 0.0, w * peak.clamp(0.0, 1.0), h],
                        2.0,
                        c(GREEN).alpha(if muted { 0.35 } else { 0.9 }),
                    );
                }
                shape
            }),
    )
    .child(label(
        if app.peak.is_none() {
            "Level unavailable"
        } else {
            ""
        },
        9.0,
        400.0,
        MUTED,
    ))
}
fn app_slider(s: &State, app: &AppAudio) -> El {
    let enabled = s.control.active && s.control.pending.is_none();
    let id = app.id.clone();
    let key = id.clone();
    let value = s.control.app_volume(&id).unwrap_or(app.volume);
    let set = id.clone();
    let step = id.clone();
    let drag = id.clone();
    let keyboard = id.clone();
    el().key(format!("mixer-slider-{key}"))
        .role("slider")
        .label(format!("{} volume", app.name))
        .focusable(enabled)
        .disabled(!enabled)
        .range_value(value as f64, 0.0, 100.0)
        .range_step(2.0)
        .w_full()
        .h(26.0)
        .shape_with(move |[w, h], _| {
            let x = (w - 16.0).max(0.0) * value as f32 / 100.0 + 8.0;
            Shape::new()
                .rounded_rect([0.0, h / 2.0 - 3.0, w, 6.0], 3.0, Color::WHITE.alpha(0.15))
                .rounded_rect(
                    [0.0, h / 2.0 - 3.0, x, 6.0],
                    3.0,
                    c(0xAFD1FA).alpha(if enabled { 0.9 } else { 0.25 }),
                )
                .rounded_rect([x - 6.0, h / 2.0 - 6.0, 12.0, 12.0], 6.0, c(INK))
        })
        .on_set_value(move |s: &mut State, v, _| {
            if enabled && v.is_finite() {
                s.control
                    .commit_app(&set, v.round().clamp(0.0, 100.0) as u8);
            }
        })
        .on_step(move |s: &mut State, delta, _| {
            if enabled {
                let current = s.control.app_volume(&step).unwrap_or(0) as i32;
                s.control.commit_app(
                    &step,
                    current
                        .saturating_add(delta.saturating_mul(2))
                        .clamp(0, 100) as u8,
                );
            }
        })
        .on_drag(move |s: &mut State, d: &mut Drag, tx| {
            if !enabled {
                return;
            }
            tx.instant();
            let v = (((d.x - 8.0) / (d.w - 16.0).max(1.0)) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            match d.phase {
                Phase::Down | Phase::Move => s.control.preview_app = Some((drag.clone(), v)),
                Phase::Up => {
                    if d.cancelled() {
                        s.control.preview_app = None;
                    } else {
                        s.control.preview_app = Some((drag.clone(), v));
                        s.control.commit_app(&drag, v);
                    }
                }
            }
        })
        .on_key(move |s: &mut State, event, _| {
            if !enabled {
                return false;
            }
            let current = s.control.app_volume(&keyboard).unwrap_or(0);
            let value = match event.key {
                Key::Left | Key::Down => current.saturating_sub(2),
                Key::Right | Key::Up => current.saturating_add(2).min(100),
                Key::Home => 0,
                Key::End => 100,
                _ => return false,
            };
            s.control.commit_app(&keyboard, value);
            true
        })
}
