//! Settings > Account's skin panel for an offline name (`horizon_launcher::skins`): the front
//! of the skin and the cape, choosing either from a PNG, and the model.
use super::*;
use gpui::RenderImage;
use horizon_launcher::skins::{self, Model};
use std::path::PathBuf;
use std::sync::Arc;

/// A baked preview, or None without one.
type Preview = Option<Arc<RenderImage>>;

pub(super) struct SkinPanel {
    /// The offline name receiving the skin.
    pub(super) name: String,
    /// The Ely.by player name whose skin is being copied.
    source_name: line_edit::LineEdit,
    source_focus: Option<FocusHandle>,
    /// The two previews, baked at the window's scale (skin, cape), or None without one.
    seen: Option<(f32, Preview, Preview)>,
    /// What the last choice did, or why not.
    note: Option<Result<String, String>>,
}

/// Points per skin texel in the preview.
const TEXEL: f32 = 6.;

fn valid_ely_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 16
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

impl Launcher {
    pub(super) fn open_skin(&mut self, name: String, cx: &mut Context<Self>) {
        self.skin = match self.skin.take() {
            Some(p) if p.name == name => None,
            _ => Some(SkinPanel {
                source_name: line_edit::LineEdit::new(name.clone(), 16, 16),
                source_focus: Some(cx.focus_handle()),
                name,
                seen: None,
                note: None,
            }),
        };
    }

    fn save_look(&mut self, change: impl FnOnce(&mut skins::Look)) -> Result<(), String> {
        let Some(name) = self.skin.as_ref().map(|p| p.name.clone()) else {
            return Ok(());
        };
        let mut accounts = Accounts::load();
        // The name may have been forgotten while a file dialog was open: keep nothing for it.
        if !accounts
            .offline
            .iter()
            .any(|n| n.eq_ignore_ascii_case(&name))
        {
            return Ok(());
        }
        let mut look = accounts.look(&name);
        change(&mut look);
        accounts.looks.insert(name.to_ascii_lowercase(), look);
        accounts.save()?;
        self.accounts = accounts;
        if let Some(p) = &mut self.skin {
            p.seen = None;
        }
        Ok(())
    }

    fn choose_look_file(&mut self, cape: bool, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Choose").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.take_look_file(path, cape);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn fetch_ely_skin(&mut self, source: String) {
        let Some(target) = self.skin.as_ref().map(|p| p.name.clone()) else {
            return;
        };
        let source = source.trim().to_owned();
        if !valid_ely_name(&source) {
            if let Some(panel) = &mut self.skin {
                panel.note = Some(Err(
                    "Enter a valid Ely.by player name (1–16 letters, numbers or underscores)."
                        .to_owned(),
                ));
            }
            return;
        }
        if !Accounts::load()
            .offline
            .iter()
            .any(|n| n.eq_ignore_ascii_case(&target))
        {
            return;
        }
        if let Some(panel) = &mut self.skin {
            panel.note = Some(Ok(tr("Getting skin from Ely.by…").to_string()));
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let url = format!("https://skinsystem.ely.by/skins/{source}.png");
            let result = backend::get_bytes(&url);
            let _ = tx.send(Msg::ElySkinDownloaded(target, source, result));
        });
    }

    pub(super) fn ely_skin_downloaded(
        &mut self,
        target: &str,
        source: &str,
        result: Result<Vec<u8>, String>,
    ) {
        let Some((current, current_source)) = self
            .skin
            .as_ref()
            .map(|panel| (panel.name.clone(), panel.source_name.text().to_owned()))
        else {
            return;
        };
        // A slower earlier request must not overwrite the skin selected by a newer request.
        if !current.eq_ignore_ascii_case(target)
            || !current_source.eq_ignore_ascii_case(source)
            || !Accounts::load()
                .offline
                .iter()
                .any(|n| n.eq_ignore_ascii_case(target))
        {
            return;
        }
        let done = result.and_then(|bytes| {
            skins::keep_bytes(&skins::dir(), target, &bytes)?;
            self.save_look(|look| look.skin = true)
        });
        if let Some(panel) = &mut self.skin {
            panel.seen = None;
            panel.note = Some(
                done.map(|()| {
                    trf(
                        "{name}'s skin was downloaded from Ely.by.",
                        &[("name", source)],
                    )
                })
                .map_err(|error| {
                    trf(
                        "Could not import skin from Ely.by: {error}",
                        &[("error", &error)],
                    )
                }),
            );
        }
    }

    pub(super) fn take_look_file(&mut self, path: PathBuf, cape: bool) {
        let Some(name) = self.skin.as_ref().map(|p| p.name.clone()) else {
            return;
        };
        // The name may have been forgotten while the file dialog was open.
        if !Accounts::load()
            .offline
            .iter()
            .any(|n| n.eq_ignore_ascii_case(&name))
        {
            return;
        }
        let done = skins::keep(&skins::dir(), &name, &path, cape).and_then(|()| {
            self.save_look(|l| match cape {
                false => l.skin = true,
                true => l.cape = true,
            })
        });
        if let Some(p) = &mut self.skin {
            let said = match cape {
                false => trf("{name}'s skin is kept.", &[("name", &name)]),
                true => trf("{name}'s cape is kept.", &[("name", &name)]),
            };
            p.note = Some(done.map(|()| said));
        }
    }

    fn previews(&mut self) -> (Preview, Preview) {
        let scale = self.scale;
        let Some(panel) = &mut self.skin else {
            return (None, None);
        };
        if let Some((s, skin, cape)) = &panel.seen {
            if *s == scale {
                return (skin.clone(), cape.clone());
            }
        }
        let look = self.accounts.look(&panel.name);
        let (skin_file, cape_file) = skins::files(&skins::dir(), &panel.name);
        let read = |f: &PathBuf| std::fs::read(f).ok();
        let skin = read(&skin_file)
            .filter(|_| look.skin)
            .and_then(|b| skins::read_skin(&b).ok())
            .map(|png| art::bake(&skins::front(&png, look.model), 16, 32, TEXEL, scale));
        let cape = read(&cape_file)
            .filter(|_| look.cape)
            .and_then(|b| skins::read_cape(&b).ok())
            .map(|png| art::bake(&skins::cape_front(&png), 10, 16, TEXEL, scale));
        panel.seen = Some((scale, skin.clone(), cape.clone()));
        (skin, cape)
    }

    /// The panel, under the offline names while open.
    pub(super) fn skin_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let name = self.skin.as_ref()?.name.clone();
        if !self.accounts.offline.iter().any(|n| n == &name) {
            self.skin = None;
            return None;
        }
        let look = self.accounts.look(&name);
        let (skin, cape) = self.previews();
        let frame = |w: f32, h: f32, image: Preview, empty: &'static str| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(w + 24.))
                .h(px(h + 24.))
                .bg(t.well)
                .border_2()
                .border_color(t.outline)
                .child(match image {
                    Some(i) => gpui::img(i).w(px(w)).h(px(h)).into_any_element(),
                    None => text(theme::CAPTION)
                        .text_color(t.muted)
                        .child(tr(empty))
                        .into_any_element(),
                })
        };
        let weak = cx.entity().downgrade();
        let model = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(text(theme::UI).text_color(t.ink).child(tr("Slim arms")))
            .child(
                switch("skin-model-slim", look.model == Model::Slim, &t).on_click(
                    move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            let _ = this.save_look(|l| {
                                l.model = if l.model == Model::Slim {
                                    Model::Classic
                                } else {
                                    Model::Slim
                                };
                            });
                            cx.notify();
                        });
                    },
                ),
            );
        let pick = |id: &'static str, label: &'static str, cape: bool, cx: &mut Context<Self>| {
            button(id, label, Kind::Secondary, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.choose_look_file(cape, cx);
                    cx.notify();
                },
            ))
        };
        let drop = |id: &'static str, label: &'static str, cape: bool, cx: &mut Context<Self>| {
            button(id, label, Kind::Ghost, &t).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    let _ = this.save_look(|l| match cape {
                        false => l.skin = false,
                        true => l.cape = false,
                    });
                    cx.notify();
                },
            ))
        };
        let mut skin_buttons = div().flex().flex_wrap().gap(px(6.)).child(pick(
            "skin-choose",
            tr("Choose a skin…"),
            false,
            cx,
        ));
        if look.skin {
            skin_buttons = skin_buttons.child(drop("skin-remove", tr("Default skin"), false, cx));
        }
        let source_focus = self.skin.as_ref().and_then(|p| p.source_focus.clone());
        let source_field = div()
            .id("skin-ely-source")
            .track_focus(source_focus.as_ref().expect("skin panel source focus"))
            .flex()
            .items_center()
            .flex_1()
            .min_w(px(120.))
            .max_w(px(220.))
            .h(px(30.))
            .px(px(10.))
            .overflow_hidden()
            .border_2()
            .border_color(t.outline)
            .bg(t.well)
            .font_family(theme::MONO)
            .text_size(px(12.))
            .cursor_text()
            .child(line_edit::content(
                &self.skin.as_ref().expect("skin panel").source_name,
                &t,
                false,
                false,
                false,
                "Skin name on Ely.by",
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                if let Some(focus) = this.skin.as_ref().and_then(|p| p.source_focus.as_ref()) {
                    window.focus(focus, cx);
                }
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                let Some(panel) = &mut this.skin else {
                    return;
                };
                match line_edit::handle(&mut panel.source_name, ev, cx) {
                    line_edit::Key::Pass => return,
                    line_edit::Key::Escape => window.blur(cx),
                    line_edit::Key::Edited => {}
                    line_edit::Key::Enter => {
                        let source = panel.source_name.text().to_owned();
                        this.fetch_ely_skin(source);
                    }
                    _ => {}
                }
                cx.stop_propagation();
                cx.notify();
            }));
        let source_field = line_edit::mouse(source_field, cx, |this| {
            &mut this.skin.as_mut().expect("skin panel").source_name
        });
        let ely_button = button("skin-ely-by", tr("Ely.by"), Kind::Secondary, &t).on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| {
                let source = this
                    .skin
                    .as_ref()
                    .map(|p| p.source_name.text().to_owned())
                    .unwrap_or_default();
                this.fetch_ely_skin(source);
                cx.notify();
            }),
        );
        let ely_buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(source_field)
            .child(ely_button);
        let mut cape_buttons = div().flex().flex_wrap().gap(px(6.)).child(pick(
            "cape-choose",
            tr("Choose a cape…"),
            true,
            cx,
        ));
        if look.cape {
            cape_buttons = cape_buttons.child(drop("cape-remove", tr("No cape"), true, cx));
        }
        let note = self.skin.as_ref().and_then(|p| p.note.clone());
        Some(
            plate(&t)
                .flex()
                .flex_col()
                .gap(px(12.))
                .px(px(16.))
                .py(px(12.))
                .when(!t.glass, |d| d.ml(px(40.)))
                .child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .child(frame(16. * TEXEL, 32. * TEXEL, skin, "Default"))
                        .child(frame(10. * TEXEL, 16. * TEXEL, cape, "No cape"))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_start()
                                .flex_1()
                                .min_w_0()
                                .gap(px(10.))
                                .child(
                                    caps(trf("{name}'s skin", &[("name", &name)]))
                                        .text_color(t.muted),
                                )
                                .child(skin_buttons)
                                .child(ely_buttons)
                                .child(model)
                                .child(cape_buttons)
                                .children(note.map(|n| match n {
                                    Ok(said) => {
                                        text(theme::CAPTION).text_color(t.muted).child(said)
                                    }
                                    Err(e) => text(theme::CAPTION).text_color(t.danger).child(e),
                                })),
                        ),
                )
                .child(
                    text(theme::CAPTION)
                        .text_color(t.muted)
                        .line_height(px(16.))
                        .child(tr(
                            "A 64×64 (or 64×32) skin PNG and a 64×32 cape PNG, kept by the \
                     launcher and given to the game when this name plays. You see them \
                     on yourself in single player and on servers that send no skin of \
                     their own; other players see them only where the server shows \
                     skins for names (SkinsRestorer: /skin).",
                        )),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::valid_ely_name;

    #[test]
    fn accepts_minecraft_player_names() {
        assert!(valid_ely_name("Alex"));
        assert!(valid_ely_name("Pavo_123"));
        assert!(valid_ely_name("abcdefghijklmnop"));
    }

    #[test]
    fn rejects_invalid_minecraft_player_names() {
        for name in ["", "seventeen_chars!!", "has space", "hyphen-name", "álex"] {
            assert!(!valid_ely_name(name), "accepted invalid name: {name}");
        }
    }
}
