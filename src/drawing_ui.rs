use super::*;
pub(super) fn view(s: &State) -> El {
    let d = &s.drawing;
    let mut page = sheet("excalidraw-page")
        .w_full()
        .h_full()
        .padding(16.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(icon(&icons::GRAPHICS, 24.0).color(c(ACCENT)))
                .child(
                    label("A little room to think.", 21.0, 400.0, INK)
                        .grow(1.0)
                        .min_w(0.0),
                )
                .child(label(
                    d.status(),
                    10.0,
                    400.0,
                    if d.notice.is_some() { ACCENT } else { MUTED },
                )),
        );
    if let Some(error) = &d.notice {
        page = page.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    label(error, 11.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .max_lines(3)
                        .wrap(),
                )
                .child(button("excalidraw-retry", "Retry", false, |s| {
                    let w = s.waker.clone();
                    s.drawing.retry(w);
                })),
        );
    }
    if d.confirm_discard {
        page = page.child(
            row()
                .key("excalidraw-close-confirmation")
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    label(
                        "The latest changes couldn't be saved. Close without them?",
                        11.0,
                        400.0,
                        ACCENT,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
                )
                .child(button("excalidraw-keep-open", "Keep open", false, |s| {
                    s.drawing.confirm_discard = false
                }))
                .child(
                    button(
                        "excalidraw-discard-close",
                        "Close without saving",
                        false,
                        |_| {},
                    )
                    .on_press_tx(|s: &mut State, tx| {
                        s.drawing.close();
                        tx.close_window();
                    }),
                ),
        );
    }
    page.child(
        el().key("excalidraw-canvas")
            .role("group")
            .label("Embedded Excalidraw canvas")
            .w_full()
            .grow(1.0)
            .min_h(100.0)
            .radius(16.0)
            .fill(c(0x11191C))
            .on_drawn_layout(|s: &mut State, rect| {
                if s.section == Section::Excalidraw && !s.automation.panel {
                    let w = s.waker.clone();
                    s.drawing.place(rect, w);
                }
            }),
    )
    .child(label(
        "EXCALIDRAW · Local canvas · Import / export from the canvas menu",
        9.0,
        400.0,
        MUTED,
    ))
}
