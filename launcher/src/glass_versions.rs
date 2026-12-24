//! PavoHorizon's published client release and locally installed builds. The default install
//! catalog is deliberately separate from upstream game releases: imported builds may still use
//! any compatible source version, while Nightly is never offered as a default installation.

use super::*;
use crate::glass_ui::{self as ui, Tone};
use horizon_theme::glass::{ink, radius};

/// A release's day as the mockup writes it ("Nov 1"), with its time in UTC when known.
pub(super) fn published(date: &str, time: &str) -> String {
    let day = date
        .get(8..10)
        .map(|d| d.trim_start_matches('0').to_string())
        .unwrap_or_default();
    let args = [("day", day.as_str())];
    let day = match date.get(5..7) {
        Some("01") => trf("Jan {day}", &args),
        Some("02") => trf("Feb {day}", &args),
        Some("03") => trf("Mar {day}", &args),
        Some("04") => trf("Apr {day}", &args),
        Some("05") => trf("May {day}", &args),
        Some("06") => trf("Jun {day}", &args),
        Some("07") => trf("Jul {day}", &args),
        Some("08") => trf("Aug {day}", &args),
        Some("09") => trf("Sep {day}", &args),
        Some("10") => trf("Oct {day}", &args),
        Some("11") => trf("Nov {day}", &args),
        Some("12") => trf("Dec {day}", &args),
        _ => date.to_string(),
    };
    if time.is_empty() {
        day
    } else {
        trf("{day}, {time} UTC", &[("day", &day), ("time", time)])
    }
}

/// A version's state beside its name: a dot and a word, 13 px at 70 % (`Latest`).
fn badge(tone: Tone, label: &str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .child(ui::dot(tone))
        .child(ui::text(13., FontWeight::NORMAL, ink::BODY).child(tr(label).to_string()))
}

impl Launcher {
    /// The glass Versions page; `on_disk` and `used` as `versions_page` measured them.
    pub(super) fn glass_versions(
        &self,
        on_disk: &dyn Fn(&String) -> Option<u64>,
        used: u64,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let wide = self.window_width >= crate::glass_home::SIDE_BY_SIDE;
        let page_title = ui::page_head(
            tr("Versions"),
            tr(
                "Install and update official PavoHorizon packages. Imported builds remain separate.",
            ),
        )
        .mb(px(28.));
        let head = if wide {
            div().flex().flex_row().items_end().child(page_title)
        } else {
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(page_title.w_full())
        };
        // The import actions (not in the mockup): a quiet line above the list.
        let import: AnyElement = if self.importing_build && self.nightly_import_progress.is_none() {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .w(px(180.))
                .child(progress_bar(None, &t))
                .child(ui::text(13., FontWeight::NORMAL, ink::QUIET).child(tr("Importing…")))
                .into_any_element()
        } else {
            let button = ui::quiet("import-build", tr("Import a game build…"), 36., &t);
            if !self.can_import_build() {
                button.opacity(0.4).cursor_default().into_any_element()
            } else {
                button
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import_build(cx)))
                    .into_any_element()
            }
        };
        let nightly_import: AnyElement = if let Some(progress) = self.nightly_import_progress {
            self.glass_progress(Some(progress), tr("Importing Nightly"))
                .into_any_element()
        } else {
            let button = ui::quiet(
                "import-official-nightly",
                tr("Import official Nightly"),
                36.,
                &t,
            );
            if !cfg!(all(target_os = "windows", target_arch = "x86_64")) || !self.can_import_build()
            {
                button.opacity(0.4).cursor_default().into_any_element()
            } else {
                button
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.import_official_nightly(cx)),
                    )
                    .into_any_element()
            }
        };
        let import_actions = if wide {
            div().flex().items_center().gap(px(8.))
        } else {
            div().flex().flex_col().items_end().gap(px(6.))
        }
        .child(import)
        .child(nightly_import);
        let mut page = div()
            .flex()
            .flex_col()
            .child(head)
            .child(self.glass_pavo_releases(on_disk, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .mb(px(10.))
                    .child(
                        ui::text(13., FontWeight::NORMAL, ink::QUIET).when(used > 0, |d| {
                            d.child(trf(
                                "Installed versions use {size}.",
                                &[("size", &megabytes(used))],
                            ))
                        }),
                    )
                    .child(import_actions),
            );
        page = page
            .children(self.import_error.clone().map(|e| notice(e, &t).mb(px(10.))))
            .children(self.glass_local_builds(
                "Native mod builds",
                native_mods::is_native,
                None,
                on_disk,
                cx,
            ))
            .children(self.glass_local_builds(
                "Imported versions",
                build_import::is_visible_imported_version,
                Some(tr(
                    "Manually imported builds and external game versions appear here. Select one to use it, or remove it here.",
                )),
                on_disk,
                cx,
            ));
        // Official PavoHorizon installs are already represented in the release panel above;
        // only independent native-mod and imported/external builds belong in the local lists.
        page
    }

    /// The official PavoHorizon releases, newest first, using the same install/select/remove
    /// card behavior as the reference launcher's Versions page.
    fn glass_pavo_releases(
        &self,
        on_disk: &dyn Fn(&String) -> Option<u64>,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .mb(px(24.))
            .child(ui::card_heading(tr("PavoHorizon releases").to_string()));
        match &self.pavo_releases {
            Load::Loading => section.child(
                ui::text(13., FontWeight::NORMAL, ink::QUIET)
                    .child(tr("Loading PavoHorizon client…")),
            ),
            Load::Failed(error) => section
                .child(notice(
                    trf(
                        "Couldn't load PavoHorizon releases. {error}",
                        &[("error", error)],
                    ),
                    &t,
                ))
                .child(
                    ui::quiet("retry-pavohorizon-releases", tr("Try again"), 36., &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.fetch_pavo_releases();
                            cx.notify();
                        }),
                    ),
                ),
            Load::Ready(releases) if releases.is_empty() => section.child(
                ui::text(13., FontWeight::NORMAL, ink::QUIET)
                    .child(tr("No PavoHorizon client package is available.")),
            ),
            Load::Ready(releases) => {
                let newest = releases.first().map(|release| release.tag.as_str());
                let latest: Vec<&str> = releases
                    .iter()
                    .take(3)
                    .map(|release| release.tag.as_str())
                    .collect();
                for release in releases.iter().take(3) {
                    let tag = release.tag.clone();
                    // The validated GitHub release name is the user-facing identity.
                    let title = release.name.clone();
                    let mut line = published(&release.date, &release.time);
                    let right = if self.removing.contains(&tag) {
                        self.glass_progress(None, tr("Removing…"))
                            .into_any_element()
                    } else if self.pavo_installing_tag.as_deref() == Some(tag.as_str()) {
                        self.glass_progress(self.pavo_download_progress, tr("Installing"))
                            .into_any_element()
                    } else if self.installed.contains(&tag) {
                        self.glass_version_actions(&tag, cx).into_any_element()
                    } else {
                        let button = ui::quiet(
                            SharedString::from(format!("install-{tag}")),
                            tr("Install"),
                            36.,
                            &t,
                        );
                        if self.importing_build
                            || self.installing.is_some()
                            || self.preparing
                            || !self.removing.is_empty()
                        {
                            button.opacity(0.4).cursor_default().into_any_element()
                        } else {
                            let release = release.clone();
                            button
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.install_pavo_build(&release, true, cx);
                                    cx.notify();
                                }))
                                .into_any_element()
                        }
                    };
                    section = section.child(self.glass_version_card(
                        &tag,
                        title,
                        &mut line,
                        newest == Some(tag.as_str()),
                        on_disk,
                        right,
                    ));
                }
                // Keep the catalog compact, but never hide an installed official client merely
                // because three newer releases have displaced it from the latest-release list.
                // These rows come from the on-disk install scan, so they remain removable even
                // when GitHub no longer returns the old release in its recent page.
                let older: Vec<String> = self
                    .installed
                    .iter()
                    .filter(|tag| tag.starts_with("client@"))
                    .filter(|tag| !latest.iter().any(|recent| recent == &tag.as_str()))
                    .cloned()
                    .collect();
                if !older.is_empty() {
                    let mut installed_older = div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .mt(px(8.))
                        .mb(px(24.))
                        .child(ui::card_heading(tr("Previously released versions").to_string()));
                    for tag in older {
                        let title = tag.strip_prefix("client@").unwrap_or(&tag).to_string();
                        let mut line = tr("Installed older version").to_string();
                        let right = if self.removing.contains(&tag) {
                            self.glass_progress(None, tr("Removing…"))
                                .into_any_element()
                        } else {
                            self.glass_version_actions(&tag, cx).into_any_element()
                        };
                        installed_older = installed_older.child(self.glass_version_card(
                            &tag, title, &mut line, false, on_disk, right,
                        ));
                    }
                    section = section.child(installed_older);
                }
                section
            }
        }
    }

    /// One version's card: its name (Newest on the first, In use on the one in use), `line`
    /// with who plays it, and `right`.
    fn glass_version_card(
        &self,
        tag: &str,
        title: String,
        line: &mut String,
        newest: bool,
        on_disk: &dyn Fn(&String) -> Option<u64>,
        right: AnyElement,
    ) -> Div {
        let t = self.theme;
        let look = ui::look();
        let installed = self.installed.iter().any(|v| v == tag);
        let in_use = self.selected().map(String::as_str) == Some(tag);
        let players: Vec<&str> = self
            .instances
            .list
            .iter()
            .filter(|i| i.java.is_none() && self.version_of(i).map(String::as_str) == Some(tag))
            .map(|i| i.name.as_str())
            .collect();
        let mut add = |part: String| {
            if !line.is_empty() {
                line.push_str(" · ");
            }
            line.push_str(&part);
        };
        if !players.is_empty() {
            add(trf("played by {names}", &[("names", &players.join(", "))]));
        } else if installed {
            add(tr("installed").to_string());
        }
        if let Some(n) = on_disk(&tag.to_string()) {
            add(trf("{size} on disk", &[("size", &megabytes(n))]));
        }
        let error = self
            .install_error
            .as_ref()
            .filter(|(e, _)| e == tag)
            .map(|(_, e)| e.clone());
        crate::glass::plate(radius::PANEL)
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(20.))
            .child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(
                                        ui::text(16., FontWeight::SEMIBOLD, ink::FULL)
                                            .line_height(px(24.))
                                            .truncate()
                                            .child(title),
                                    )
                                    .when(newest, |d| {
                                        d.child(badge(Tone::Accent(look.accent_soft), "Newest"))
                                    })
                                    .when(in_use, |d| d.child(badge(Tone::Live, "In use"))),
                            )
                            .child(
                                ui::text(13., FontWeight::NORMAL, 0.6)
                                    .line_height(px(19.5))
                                    .truncate()
                                    .child(line.clone()),
                            ),
                    )
                    .child(div().relative().flex().flex_none().child(right)),
            )
            .children(error.map(|e| notice(e, &t)))
    }

    /// What a release's card offers on its right: its install's progress, Install, or Use and
    /// the bin once installed.
    fn glass_release_action(&self, release: &Release, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let tag = release.tag.clone();
        if let Some((_, p)) = self.installing.as_ref().filter(|(t, _)| *t == tag) {
            return self
                .glass_progress(Some(*p), tr("Installing"))
                .into_any_element();
        }
        if self.removing.contains(&tag) {
            return self
                .glass_progress(None, tr("Removing…"))
                .into_any_element();
        }
        if self.installed.contains(&tag) {
            if backend::needs_game_architecture_install(&tag, release) {
                let b = ui::quiet(
                    SharedString::from(format!("install-selected-architecture-{tag}")),
                    tr("Install selected build"),
                    36.,
                    &t,
                );
                if self.installing.is_some() {
                    return b.opacity(0.4).cursor_default().into_any_element();
                }
                let release = release.clone();
                return b
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.install(&release);
                        cx.notify();
                    }))
                    .into_any_element();
            }
            return self.glass_version_actions(&tag, cx).into_any_element();
        }
        if release.asset.is_none() {
            return ui::text(13., FontWeight::NORMAL, ink::QUIET)
                .child(tr("No build for this platform"))
                .into_any_element();
        }
        let b = ui::quiet(
            SharedString::from(format!("install-{tag}")),
            tr("Install"),
            36.,
            &t,
        );
        if self.installing.is_some() {
            b.opacity(0.4).cursor_default().into_any_element()
        } else {
            let release = release.clone();
            b.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.install(&release);
                cx.notify();
            }))
            .into_any_element()
        }
    }

    /// A bar with its word, 180 px: an install's progress, or a removal's.
    fn glass_progress(&self, fraction: Option<f32>, label: &str) -> Div {
        let t = self.theme;
        let word = match fraction {
            Some(p) => format!("{:.0}%", p * 100.),
            None => label.to_string(),
        };
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .w(px(180.))
            .child(progress_bar(fraction.map(|_| self.bar), &t))
            .child(
                ui::text(13., FontWeight::NORMAL, ink::QUIET)
                    .flex_none()
                    .child(word),
            )
    }

    /// An installed version's actions: Use (when it isn't the one in use) and the bin, which asks
    /// again before it removes.
    fn glass_version_actions(&self, tag: &str, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let selected = self.selected().map(String::as_str) == Some(tag);
        let confirming = self.confirm_remove.as_deref() == Some(tag);
        let (t1, t2, t3) = (tag.to_string(), tag.to_string(), tag.to_string());
        let mut d = div().flex().items_center().gap(px(8.));
        if confirming {
            return d
                .child(
                    button(format!("remove-cancel-{tag}"), "Cancel", Kind::Ghost, &t).on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.confirm_remove = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    ui::quiet(
                        SharedString::from(format!("remove-{tag}")),
                        tr("Remove for good"),
                        36.,
                        &t,
                    )
                    .text_color(ui::danger())
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.remove(&t2);
                            cx.notify();
                        },
                    )),
                );
        }
        if !selected {
            d = d.child(
                ui::quiet(SharedString::from(format!("use-{tag}")), tr("Use"), 36., &t).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.settings.selected = Some(t1.clone());
                        this.save_settings();
                        cx.notify();
                    }),
                ),
            );
        }
        d.child(
            ui::icon_button(
                SharedString::from(format!("bin-{tag}")),
                "delete-02",
                36.,
                17.,
                radius::CONTROL,
                false,
                &t,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.confirm_remove = Some(t3.clone());
                cx.notify();
            })),
        )
    }

    /// The installed builds of one kind made here, as cards under a small heading; None when
    /// there are none.
    fn glass_local_builds(
        &self,
        title: &str,
        is: fn(&str) -> bool,
        notice_: Option<&str>,
        on_disk: &dyn Fn(&String) -> Option<u64>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let tags: Vec<String> = self
            .installed
            .iter()
            .chain(&self.removing)
            .filter(|v| is(v))
            .cloned()
            .collect();
        (!tags.is_empty()).then(|| {
            let mut d = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .mb(px(24.))
                .child(ui::card_heading(tr(title).to_string()))
                // This is explanatory copy, not a failure state: keep it neutral and
                // informational instead of reusing the red error notice treatment.
                .children(notice_.map(|n| quiet_note(n.to_string(), &self.theme)));
            for tag in tags {
                let mut line = Vec::new();
                if let Some(about) = native_mods::about(&tag) {
                    line.push(trf("Built on {base}", &[("base", &about.base)]));
                }
                if let Some(about) = build_import::about(&tag) {
                    let base = build_import::label(&about.base)
                        .or_else(|| horizon_launcher::nightly::label(&about.base))
                        .unwrap_or(about.base);
                    line.push(trf("Game files from {base}", &[("base", &base)]));
                    if let Some(release) = build_import::pavo_release_tag(&tag) {
                        line.push(release);
                    }
                    line.push(about.file);
                }
                let mut line = line.join(" · ");
                let right = if self.removing.contains(&tag) {
                    self.glass_progress(None, tr("Removing…"))
                        .into_any_element()
                } else {
                    self.glass_version_actions(&tag, cx).into_any_element()
                };
                let title = native_mods::about(&tag)
                    .map(|about| {
                        let base = about
                            .base
                            .strip_prefix("client@")
                            .map(str::to_owned)
                            .or_else(|| build_import::label(&about.base))
                            .or_else(|| horizon_launcher::nightly::label(&about.base))
                            .unwrap_or_else(|| about.base.trim_start_matches('v').to_string());
                        format!("{base} (Modded)")
                    })
                    .or_else(|| build_import::label(&tag))
                    .or_else(|| horizon_launcher::nightly::label(&tag))
                    .unwrap_or_else(|| tag.trim_start_matches('v').to_string());
                d = d.child(self.glass_version_card(&tag, title, &mut line, false, on_disk, right));
            }
            d
        })
    }
}
