use super::*;
use crate::control::{Action, MediaCommand, RadioKind};
use rune::{Drag, Key, Phase};
#[path = "mixer_ui.rs"]
mod mixer_ui;
fn card(key: &str) -> El {
    col()
        .key(key)
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .padding(20.0)
        .gap(12.0)
        .radius(20.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(0.055))
        .border(1.0, Color::WHITE.alpha(0.10))
}
pub fn view(s: &State) -> El {
    let mut page = sheet("control-page")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .gap(5.0)
                        .child(label("Control Center.", 30.0, 400.0, INK))
                        .child(label("A few essentials. Right here.", 12.0, 400.0, MUTED)),
                )
                .child(icon_button(
                    "control-refresh",
                    "Refresh controls",
                    &icons::REFRESH,
                    |s| s.control.refresh(),
                )),
        );
    if let Some(notice) = &s.control.notice {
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
                .child(button("control-dismiss", "Dismiss", false, |s| {
                    s.control.notice = None
                })),
        );
    }
    let dashboard = col()
        .key("control-dashboard")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .scroll(ScrollSpec::default());
    let dashboard = if s.control.mixer_open {
        dashboard.child(mixer_ui::view(s))
    } else {
        dashboard
            .child(
                row()
                    .w_full()
                    .h(204.0)
                    .gap(14.0)
                    .child(audio(s))
                    .child(media(s)),
            )
            .child(
                row()
                    .w_full()
                    .h(188.0)
                    .gap(14.0)
                    .child(display(s))
                    .child(connectivity(s)),
            )
    };
    page.child(dashboard).child(
        label(
            if s.control.pending.is_some() {
                "Applying…"
            } else if s.control.snapshot.is_none() {
                "Reading your controls…"
            } else {
                "System controls · refresh pauses when this section is hidden"
            },
            10.0,
            400.0,
            MUTED,
        )
        .key("control-status"),
    )
}
fn audio(s: &State) -> El {
    let current = s.control.snapshot.as_ref().and_then(|s| s.audio.as_ref());
    let mut panel = card("control-audio").h(204.0);
    if s.control.output_picker {
        panel = panel.child(
            row()
                .w_full()
                .center_y()
                .child(eyebrow("AUDIO OUTPUT", MUTED))
                .child(spacer())
                .child(button("control-output-close", "Back", false, |s| {
                    s.control.output_picker = false
                })),
        );
        let mut list = col()
            .key("control-outputs")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(6.0)
            .scroll(ScrollSpec::default());
        if let Some(audio) = current {
            for (i, output) in audio.outputs.iter().enumerate() {
                let id = output.id.clone();
                let active = id == audio.id;
                let enabled = audio.switch_available && s.control.pending.is_none();
                list = list.child(
                    row()
                        .key(format!("control-output-{i}"))
                        .role("button")
                        .label(format!("Use {}", output.name))
                        .focusable(true)
                        .w_full()
                        .h(36.0)
                        .px(10.0)
                        .gap(8.0)
                        .center_y()
                        .radius(9.0)
                        .fill(Color::WHITE.alpha(if active { 0.12 } else { 0.025 }))
                        .hover(Color::WHITE.alpha(0.12))
                        .disabled(s.control.pending.is_some() || !audio.switch_available)
                        .on_press(move |s: &mut State| {
                            if !enabled {
                                return;
                            }
                            if !active {
                                s.control.apply(Action::Output(id.clone()));
                            }
                            s.control.output_picker = false;
                        })
                        .child(
                            icon(if active { &icons::CHECK } else { &icons::SOUND }, 15.0)
                                .color(c(if active { ACCENT } else { MUTED })),
                        )
                        .child(
                            label(&output.name, 11.0, 400.0, INK)
                                .grow(1.0)
                                .min_w(0.0)
                                .truncate(),
                        ),
                );
            }
        }
        return panel.child(list);
    }
    panel = panel.child(
        row()
            .w_full()
            .center_y()
            .child(eyebrow("SOUND", MUTED))
            .child(spacer())
            .child(
                button("control-mixer-open", "App audio", false, |s| {
                    if s.control.pending.is_none()
                        && s.control
                            .snapshot
                            .as_ref()
                            .is_some_and(|s| s.audio.is_some())
                    {
                        s.control.set_mixer(true);
                    }
                })
                .disabled(current.is_none() || s.control.pending.is_some()),
            )
            .child(
                icon_button(
                    "control-mute",
                    if current.is_some_and(|a| a.muted) {
                        "Unmute"
                    } else {
                        "Mute"
                    },
                    if current.is_some_and(|a| a.muted) {
                        &icons::MUTE
                    } else {
                        &icons::VOLUME
                    },
                    |s| {
                        if let Some(a) = s.control.snapshot.as_ref().and_then(|s| s.audio.as_ref())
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
    );
    panel = panel
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(label(
                    s.control
                        .volume()
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "—".into()),
                    34.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    if current.is_some_and(|a| a.muted) {
                        "muted"
                    } else {
                        "volume"
                    },
                    11.0,
                    400.0,
                    MUTED,
                )),
        )
        .child(slider(s, false));
    let name = current
        .map(|a| a.name.as_str())
        .unwrap_or("Audio unavailable");
    panel.child(
        row()
            .key("control-output-picker")
            .w_full()
            .gap(8.0)
            .center_y()
            .role("button")
            .label("Choose system audio output")
            .help(
                s.control
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.audio_error.as_deref())
                    .unwrap_or(name),
            )
            .focusable(true)
            .disabled(current.is_none_or(|a| !a.switch_available) || s.control.pending.is_some())
            .on_press(|s: &mut State| {
                if s.control.pending.is_none()
                    && s.control
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.audio.as_ref())
                        .is_some_and(|a| a.switch_available)
                {
                    s.control.output_picker = true;
                }
            })
            .child(icon(&icons::SOUND, 14.0).color(c(MUTED)))
            .child(
                label(name, 11.0, 400.0, INK)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(icon(&icons::NEXT, 14.0).color(c(MUTED))),
    )
}
fn slider(s: &State, brightness: bool) -> El {
    let value = if brightness {
        s.control.brightness()
    } else {
        s.control.volume()
    };
    let enabled = value.is_some() && s.control.pending.is_none();
    let value = value.unwrap_or(0);
    el().key(if brightness {
        "control-brightness-slider"
    } else {
        "control-volume-slider"
    })
    .role("slider")
    .label(if brightness {
        "Display brightness"
    } else {
        "Output volume"
    })
    .focusable(enabled)
    .disabled(!enabled)
    .range_value(value as f64, if brightness { 1.0 } else { 0.0 }, 100.0)
    .range_step(2.0)
    .on_set_value(move |s: &mut State, value, _| {
        if !enabled || !value.is_finite() {
            return;
        }
        let value = value
            .round()
            .clamp(if brightness { 1.0 } else { 0.0 }, 100.0) as u8;
        if brightness {
            s.control.commit_brightness(value);
        } else {
            s.control.commit_volume(value);
        }
    })
    .on_step(move |s: &mut State, delta, _| {
        if !enabled {
            return;
        }
        let current = if brightness {
            s.control.brightness()
        } else {
            s.control.volume()
        }
        .unwrap_or(0) as i32;
        let value = current
            .saturating_add(delta.saturating_mul(2))
            .clamp(if brightness { 1 } else { 0 }, 100) as u8;
        if brightness {
            s.control.commit_brightness(value);
        } else {
            s.control.commit_volume(value);
        }
    })
    .w_full()
    .h(26.0)
    .shape_with(move |[w, h], _| {
        let position = (value as f32 / 100.0) * (w - 16.0).max(0.0) + 8.0;
        Shape::new()
            .rounded_rect([0.0, h / 2.0 - 3.0, w, 6.0], 3.0, Color::WHITE.alpha(0.15))
            .rounded_rect(
                [0.0, h / 2.0 - 3.0, position, 6.0],
                3.0,
                c(if brightness { 0xEED398 } else { 0xAFD1FA }).alpha(if enabled {
                    0.9
                } else {
                    0.2
                }),
            )
            .rounded_rect(
                [position - 7.0, h / 2.0 - 7.0, 14.0, 14.0],
                7.0,
                c(INK).alpha(if enabled { 1.0 } else { 0.3 }),
            )
    })
    .on_drag(move |s: &mut State, d: &mut Drag, tx| {
        if !enabled {
            return;
        }
        tx.instant();
        let value = (((d.x - 8.0) / (d.w - 16.0).max(1.0)) * 100.0)
            .round()
            .clamp(if brightness { 1.0 } else { 0.0 }, 100.0) as u8;
        match d.phase {
            Phase::Down | Phase::Move => {
                if brightness {
                    s.control.preview_brightness = Some(value);
                } else {
                    s.control.preview_volume = Some(value);
                }
            }
            Phase::Up => {
                if d.cancelled() {
                    if brightness {
                        s.control.preview_brightness = None;
                    } else {
                        s.control.preview_volume = None;
                    }
                } else if brightness {
                    s.control.preview_brightness = Some(value);
                    s.control.commit_brightness(value);
                } else {
                    s.control.preview_volume = Some(value);
                    s.control.commit_volume(value);
                }
            }
        }
    })
    .on_key(move |s: &mut State, event, _| {
        if !enabled {
            return false;
        }
        let current = if brightness {
            s.control.brightness()
        } else {
            s.control.volume()
        }
        .unwrap_or(0);
        let value = match event.key {
            Key::Left | Key::Down => current.saturating_sub(2),
            Key::Right | Key::Up => current.saturating_add(2).min(100),
            Key::Home => {
                if brightness {
                    1
                } else {
                    0
                }
            }
            Key::End => 100,
            _ => return false,
        };
        if brightness {
            s.control.commit_brightness(value);
        } else {
            s.control.commit_volume(value);
        }
        true
    })
}
fn media(s: &State) -> El {
    let current = s.control.snapshot.as_ref().and_then(|s| s.media.as_ref());
    let mut panel = card("control-media")
        .h(204.0)
        .child(eyebrow("NOW PLAYING", MUTED));
    if let Some(m) = current {
        panel = panel.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    el().size(50.0, 50.0)
                        .center()
                        .radius(15.0)
                        .fill(c(0xCDBFF0).alpha(0.12))
                        .child(icon(&icons::SOUND, 26.0).color(c(0xCDBFF0))),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(5.0)
                        .child(
                            label(
                                if m.title.is_empty() {
                                    "Untitled media"
                                } else {
                                    &m.title
                                },
                                16.0,
                                500.0,
                                INK,
                            )
                            .truncate()
                            .help(&m.title),
                        )
                        .child(
                            label(
                                if m.artist.is_empty() {
                                    &m.source
                                } else {
                                    &m.artist
                                },
                                11.0,
                                400.0,
                                MUTED,
                            )
                            .truncate(),
                        ),
                ),
        );
        let controls = [
            (
                "control-media-previous",
                "Previous",
                &icons::PREVIOUS,
                MediaCommand::Previous,
                m.can_previous,
            ),
            (
                "control-media-toggle",
                if m.playing { "Pause" } else { "Play" },
                if m.playing {
                    &icons::PAUSE
                } else {
                    &icons::PLAY
                },
                MediaCommand::Toggle,
                m.can_play,
            ),
            (
                "control-media-next",
                "Next",
                &icons::FORWARD,
                MediaCommand::Next,
                m.can_next,
            ),
        ];
        let mut actions = row().w_full().gap(20.0).center();
        for (key, title, glyph, command, enabled) in controls {
            let id = m.id.clone();
            actions = actions.child(
                icon_button(key, title, glyph, move |s| {
                    if !enabled {
                        return;
                    }
                    s.control.apply(Action::Media {
                        id: id.clone(),
                        command,
                    })
                })
                .disabled(!enabled || s.control.pending.is_some())
                .opacity(if enabled { 1.0 } else { 0.3 }),
            );
        }
        panel.child(spacer()).child(actions)
    } else {
        panel
            .child(spacer())
            .child(label(
                if s.control
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.media_error.is_some())
                {
                    "Media controls unavailable."
                } else {
                    "Nothing playing right now."
                },
                18.0,
                400.0,
                INK,
            ))
            .child(
                label(
                    if s.control
                        .snapshot
                        .as_ref()
                        .is_some_and(|s| s.media_error.is_some())
                    {
                        "Refresh to reconnect to Windows media controls."
                    } else {
                        "Media controls appear when an app shares a session."
                    },
                    11.0,
                    400.0,
                    MUTED,
                )
                .wrap(),
            )
            .child(spacer())
    }
}
fn display(s: &State) -> El {
    let value = s.control.brightness();
    let panel = card("control-display")
        .h(188.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(eyebrow("DISPLAY", MUTED))
                .child(spacer())
                .child(icon(&icons::SUN, 20.0).color(c(0xEED398))),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(label(
                    value.map(|n| n.to_string()).unwrap_or_else(|| "—".into()),
                    32.0,
                    400.0,
                    INK,
                ))
                .child(label("brightness", 11.0, 400.0, MUTED)),
        )
        .child(slider(s, true));
    panel.child(
        label(
            if value.is_some() {
                "Built-in display · drag or use arrow keys"
            } else {
                "Brightness is unavailable on this display."
            },
            10.0,
            400.0,
            MUTED,
        )
        .wrap(),
    )
}
fn connectivity(s: &State) -> El {
    let snapshot = s.control.snapshot.as_ref();
    let mut panel = card("control-connectivity")
        .h(188.0)
        .padding(16.0)
        .gap(10.0);
    let mut radios = row().w_full().gap(10.0).h(94.0);
    for kind in [RadioKind::Wifi, RadioKind::Bluetooth] {
        let radio = snapshot.and_then(|s| s.radios.iter().find(|r| r.kind == kind));
        let on = radio.is_some_and(|r| r.on);
        let available = radio.is_some_and(|r| r.writable) && s.control.pending.is_none();
        let detail = if kind == RadioKind::Wifi && on {
            snapshot.and_then(|s| s.ssid.as_deref()).unwrap_or("On")
        } else if radio.is_none() {
            "Unavailable"
        } else if on {
            "On"
        } else {
            "Off"
        };
        let id = radio.map(|r| r.id.clone());
        radios = radios.child(
            col()
                .key(if kind == RadioKind::Wifi {
                    "control-wifi"
                } else {
                    "control-bluetooth"
                })
                .role("button")
                .label(format!("Toggle {}", kind.name()))
                .checked(on)
                .focusable(available)
                .disabled(!available)
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .padding(12.0)
                .gap(8.0)
                .radius(13.0)
                .fill(c(if on { 0xAFD1FA } else { MUTED }).alpha(if on { 0.14 } else { 0.05 }))
                .hover(Color::WHITE.alpha(0.1))
                .on_press(move |s: &mut State| {
                    if !available {
                        return;
                    }
                    if let Some(id) = &id {
                        s.control.apply(Action::Radio {
                            id: id.clone(),
                            on: !on,
                        });
                    }
                })
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(
                            icon(
                                if kind == RadioKind::Wifi {
                                    &icons::NETWORK
                                } else {
                                    &icons::BLUETOOTH
                                },
                                18.0,
                            )
                            .color(c(if on {
                                0xAFD1FA
                            } else {
                                MUTED
                            })),
                        )
                        .child(label(kind.name(), 11.0, 500.0, INK)),
                )
                .child(
                    label(detail, 10.0, 400.0, MUTED).truncate().help(
                        radio
                            .map(|r| r.name.as_str())
                            .unwrap_or("Windows did not expose this radio."),
                    ),
                ),
        );
    }
    panel = panel.child(radios).child(line());
    let battery = snapshot.and_then(|s| s.battery.as_ref());
    let title = match battery {
        Some(b) if b.present => b
            .percent
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "Battery".into()),
        Some(b) => if b.plugged { "AC power" } else { "No battery" }.into(),
        None => "Power unavailable".into(),
    };
    let detail = match battery {
        Some(b) if !b.present => "No battery detected".into(),
        Some(b) if b.charging => "Charging".into(),
        Some(b) if b.plugged => "Plugged in".into(),
        Some(b) => b
            .minutes
            .map(|m| format!("{}h {}m remaining", m / 60, m % 60))
            .unwrap_or_else(|| {
                if b.saver {
                    "Energy saver".into()
                } else {
                    "On battery".into()
                }
            }),
        None => String::new(),
    };
    panel.child(
        row()
            .key("control-battery")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(&icons::BATTERY, 20.0).color(c(GREEN)))
            .child(label(title, 13.0, 500.0, INK))
            .child(spacer())
            .child(label(detail, 10.0, 400.0, MUTED).truncate()),
    )
}
