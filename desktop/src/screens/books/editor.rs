use super::*;
use crate::{files, labels, pictures};
use gpui::PathPromptOptions;
use memora::domain::subject::PALETTE;

impl Books {
    pub(super) fn cancel_edit(&mut self) {
        self.pending = None;
        self.editing = None;
        self.error = None;
    }
    fn close_editor(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.cancel_edit();
        focus_on(
            if self.subject.is_some() {
                &self.back
            } else {
                &self.opener
            },
            w,
            cx,
        );
        cx.notify()
    }
    fn photo(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Image personnelle".into()),
        });
        self.error = None;
        self.pending = Some(cx.spawn_in(w, async move |this, cx| {
            let result = match chosen.await {
                Ok(Ok(Some(paths))) if !paths.is_empty() => {
                    let path = paths[0].clone();
                    let work = cx.background_executor().spawn(async move {
                        let bytes = files::read(&path, pictures::MAX_SOURCE_BYTES)
                            .map_err(|e| e.reason())?;
                        pictures::prepare(&bytes).map_err(str::to_owned)
                    });
                    let limit = cx.background_executor().timer(files::PATIENCE);
                    Some(
                        files::within(limit, work)
                            .await
                            .unwrap_or_else(|| Err(files::TOO_LONG.into())),
                    )
                }
                Ok(Err(_)) => Some(Err("Impossible de choisir cette image.".into())),
                _ => None,
            };
            let _ = this.update_in(cx, |this, _, cx| {
                this.pending = None;
                if let (Some((_, draft)), Some(result)) = (&mut this.editing, result) {
                    match result {
                        Ok(p) => draft.photo = Some(p),
                        Err(e) => this.error = Some(e),
                    }
                }
                cx.notify()
            });
        }));
        cx.notify()
    }
    pub(super) fn editor(
        &self,
        i: usize,
        d: &Cover,
        shelf: &Shelf,
        c: Palette,
        cx: &Context<Self>,
    ) -> Div {
        let subject = &shelf.catalog[i].0;
        let default = art::default_cover(subject, i);
        let mut colors = row();
        for (k, (color, name)) in PALETTE.into_iter().zip(labels::COLORS).enumerate() {
            colors = colors.child(
                Button::new(
                    ("teinte", k),
                    name,
                    c,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some((_, d)) = &mut this.editing {
                            d.tint = color;
                            this.tint
                                .update(cx, |field, cx| field.set_text(&color.to_string(), cx));
                            this.error = None;
                            cx.notify()
                        }
                    }),
                )
                .option(color == d.tint)
                .swatch(color),
            )
        }
        let mut motifs = row();
        for (k, (name, drawing)) in art::DESIGNS.into_iter().enumerate() {
            motifs = motifs.child(
                Button::new(
                    ("motif", k),
                    "",
                    c,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Some((_, d)) = &mut this.editing {
                            d.motif = k;
                            d.photo = None;
                            this.error = None;
                            cx.notify()
                        }
                    }),
                )
                .spoken(name)
                .option(k == d.motif && d.photo.is_none())
                .before(div().child(crate::ui::drawing::colored(drawing, 3.)))
                .disabled(self.pending.is_some()),
            )
        }
        let save = cx.listener(|this, _: &ClickEvent, w, cx| {
            if let (Some((i, d)), Ok(shelf)) = (&this.editing, &this.shelf) {
                let id = &shelf.catalog[*i].0.id;
                let Ok(tint) = this.tint.read(cx).text().parse() else {
                    this.error =
                        Some("Utilise six chiffres hexadécimaux, par exemple #4338CA.".into());
                    cx.notify();
                    return;
                };
                let mut d = d.clone();
                d.tint = tint;
                if this
                    .state
                    .update(cx, |state, cx| {
                        state.run(cx, |s| s.save_cover(id, shelf.selected, &d))
                    })
                    .is_ok()
                {
                    this.close_editor(w, cx)
                }
            }
        });
        panel(c)
            .child(
                row()
                    .justify_between()
                    .child(heading(
                        "titre",
                        1,
                        format!("Couverture · {} – {}", shelf.selected, shelf.selected + 1),
                    ))
                    .child(
                        Button::new(
                            "annuler",
                            "Annuler",
                            c,
                            cx.listener(|this, _: &ClickEvent, w, cx| this.close_editor(w, cx)),
                        )
                        .tracked(&self.back),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .max_w(rems(19.))
                    .mb_4()
                    .child(art::binder(subject, i, d)),
            )
            .child(heading("teinte", 2, "Couleur de la couverture"))
            .child(colors)
            .child(self.tint.clone())
            .child(row().child(Button::new(
                "apercu",
                "Aperçu de la couleur",
                c,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some((_, d)) = &mut this.editing {
                        match this.tint.read(cx).text().parse() {
                            Ok(tint) => {
                                d.tint = tint;
                                this.error = None
                            }
                            Err(_) => {
                                this.error = Some(
                                    "Utilise six chiffres hexadécimaux, par exemple #4338CA."
                                        .into(),
                                )
                            }
                        }
                        cx.notify()
                    }
                }),
            )))
            .child(heading("dessin", 2, "Illustration"))
            .child(motifs)
            .child(
                row().child(
                    Button::new(
                        "photo",
                        "Image personnelle",
                        c,
                        cx.listener(|this, _: &ClickEvent, w, cx| this.photo(w, cx)),
                    )
                    .disabled(self.pending.is_some()),
                ),
            )
            .child(
                paragraph(
                    "local",
                    "Image PNG ou JPEG. Enregistrement local sur cet ordinateur.",
                )
                .text_color(c.muted),
            )
            .children(
                self.error
                    .as_ref()
                    .map(|e| paragraph("erreur", e.clone()).text_color(c.danger)),
            )
            .child(
                row()
                    .child(
                        Button::new(
                            "reset",
                            "Réinitialiser",
                            c,
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.tint.update(cx, |field, cx| {
                                    field.set_text(&default.tint.to_string(), cx)
                                });
                                this.editing = Some((i, default.clone()));
                                this.error = None;
                                cx.notify()
                            }),
                        )
                        .disabled(self.pending.is_some()),
                    )
                    .child(
                        Button::new("sauver", "Enregistrer la couverture", c, save)
                            .primary()
                            .disabled(self.pending.is_some()),
                    ),
            )
    }
}
