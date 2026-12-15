//! Home's tabbed panel in the glass look (the mockup's `TabbedPanel` and `Overview`,
//! `launcher-views.tsx`): one glass plate whose top-left corner is the tab strip, and under it
//! the open tab. Overview shows the instance's last screenshots beside the newest patch log,
//! then what Play still needs (the launcher's rows). Dark appearance only.
use super::*;
use crate::glass_ui::{self as ui, white};
use home_tabs::HomeTab;
use horizon_theme::glass::{ink, radius};

/// The tabbed panel's own body is at least this tall (`min-h-[340px]`), and so is the patch log.
const BODY: f32 = 340.;
/// The game log's lines in Overview: what its 200 px show (16 px around, 21 px a line).
const OVERVIEW_LOG: usize = 8;

impl Launcher {
    /// The tabbed panel: the strip, then the open tab. `rows`: what Overview shows under its
    /// screenshots and patch log (what Play needs, the open export or launch panel).
    pub(super) fn glass_home_tabs(&mut self, rows: Div, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let tabs = self.home_tab_list(cx);
        let open = tabs
            .iter()
            .map(|(tab, _)| *tab)
            .find(|tab| *tab == self.home_tab)
            .unwrap_or(HomeTab::Overview);
        let strip = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .px(px(8.))
            .pt(px(8.))
            .pb(px(4.))
            .child(crate::glass::measure(self.home_strip.clone()))
            .children(tabs.into_iter().map(|(tab, count)| {
                let (name, icon) = match tab {
                    HomeTab::Overview => (tr("Overview"), Some("dashboard-square-01")),
                    HomeTab::Mods => (tr("Mods"), Some("puzzle")),
                    HomeTab::Worlds => (tr("Worlds"), Some("earth")),
                    HomeTab::Multiplayer => (tr("Multiplayer"), Some("user-multiple-02")),
                    HomeTab::Packs => (tr("Textures"), None),
                    HomeTab::Shaders => (tr("Shaders"), None),
                    HomeTab::Screenshots => (tr("Screenshots"), None),
                    HomeTab::Console => (tr("Console"), Some("computer-terminal-01")),
                };
                ui::count_tab(
                    format!("home-tab-{tab:?}"),
                    icon,
                    name,
                    count.filter(|n| *n > 0),
                    tab == open,
                    &t,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.home_tab = tab;
                    cx.notify();
                }))
            }));
        let body: Option<AnyElement> = match open {
            HomeTab::Overview => Some(self.glass_overview(rows, cx).into_any_element()),
            HomeTab::Mods => Some(self.glass_instance_mods(cx).into_any_element()),
            HomeTab::Worlds => self.glass_worlds(cx).map(IntoElement::into_any_element),
            HomeTab::Multiplayer => self
                .glass_multiplayer(cx)
                .map(IntoElement::into_any_element),
            HomeTab::Packs => self
                .glass_packs(horizon_launcher::packs::Kind::Resource, cx)
                .map(IntoElement::into_any_element),
            HomeTab::Shaders => self
                .glass_packs(horizon_launcher::packs::Kind::Shader, cx)
                .map(IntoElement::into_any_element),
            HomeTab::Screenshots => self
                .glass_screenshots(cx)
                .map(IntoElement::into_any_element),
            HomeTab::Console => self.glass_console(cx).map(IntoElement::into_any_element),
        };
        div()
            .relative()
            // `mt-12` under the head, of which Home's own gap gives 28.
            .mt(px(20.))
            .child(crate::glass::tabbed(self.home_strip.clone()))
            .child(div().relative().flex().child(strip))
            .child(
                div().relative().p(px(8.)).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .min_h(px(BODY))
                        .px(px(4.))
                        .pt(px(8.))
                        .pb(px(4.))
                        .children(body),
                ),
            )
    }

    /// Overview: the last screenshots and the patch log side by side, then `rows`.
    fn glass_overview(&mut self, rows: Div, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(20.))
            .children(self.overview_log())
            .child(self.overview_shots(cx))
            .child(rows)
    }

    /// The game log while this instance prepares, starts or runs (the mockup's, over the
    /// screenshots): its newest lines, as many as `max-h-[200px]` shows scrolled to the end.
    fn overview_log(&self) -> Option<Div> {
        let instance = self.selected_instance()?;
        let mine = match (&self.client, &self.starting_client) {
            (Some(_), _) => self.client_home.as_ref() == Some(&instance.home),
            (None, Some(starting)) => *starting == instance.id || self.selected() == Some(starting),
            (None, None) => self.preparing,
        };
        if !mine || self.prepare_log.is_empty() {
            return None;
        }
        let count = self.prepare_log.len();
        let shown = self
            .prepare_log
            .iter()
            .skip(count.saturating_sub(OVERVIEW_LOG));
        Some(
            div()
                .flex()
                .flex_col()
                .px(px(12.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .justify_between()
                        .child(card_title(tr("Game log")))
                        .child(ui::text(13., FontWeight::NORMAL, ink::QUIET).child(
                            if count == 1 {
                                tr("1 line").to_string()
                            } else {
                                trf("{count} lines", &[("count", &count.to_string())])
                            },
                        )),
                )
                .child(
                    div()
                        .mt(px(12.))
                        .p(px(16.))
                        .rounded(px(radius::ROW))
                        .bg(gpui::black().opacity(0.25))
                        .font_family(theme::MONO)
                        .text_size(px(12.))
                        .line_height(px(21.))
                        .text_color(white(0.75))
                        .children(shown.map(|line| div().truncate().child(line.clone()))),
                ),
        )
    }

    /// The instance's three newest screenshots (the first twice as big when there are three),
    /// "See all" opening the Screenshots tab; a line about F2 while there are none.
    fn overview_shots(&mut self, cx: &mut Context<Self>) -> Div {
        let count = self.screenshots_count();
        let shots: Vec<_> = self.screenshots.list.iter().take(3).cloned().collect();
        let pictures: Vec<AnyElement> = shots
            .iter()
            .map(|s| self.shot_picture(&s.path, cx))
            .collect();
        let privacy = self.shots_privacy(cx);
        let see_all = || {
            cx.listener(
                |this: &mut Self, _: &ClickEvent, _, cx: &mut Context<Self>| {
                    this.home_tab = HomeTab::Screenshots;
                    cx.notify();
                },
            )
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .h(px(32.))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .child(card_title(tr("Screenshots")))
                    .children((count > 0).then(|| {
                        ui::text(16., FontWeight::NORMAL, ink::DIM).child(count.to_string())
                    })),
            )
            .children((count > 0).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(privacy)
                    .child(
                        ui::text(13., FontWeight::NORMAL, ink::NOTE)
                            .id("shots-see-all")
                            .cursor_pointer()
                            .hover(|s| s.text_color(white(ink::FULL)))
                            .child(tr("See all"))
                            .on_click(see_all()),
                    )
            }));
        let mut pictures = pictures.into_iter();
        let mut shot = |i: usize| {
            div()
                .id(SharedString::from(format!("overview-shot-{i}")))
                .overflow_hidden()
                .rounded(px(radius::ROW))
                .cursor_pointer()
                .children(pictures.next())
        };
        let body = match shots.len() {
            0 => ui::text(14., FontWeight::NORMAL, ink::NOTE)
                .mt(px(8.))
                .child(tr("No screenshots yet. Press F2 in the game."))
                .into_any_element(),
            n if n >= 3 => {
                let first = shot(0).flex_1().h_full().on_click(see_all());
                let rest: Vec<_> = (1..n)
                    .map(|i| shot(i).flex_1().w_full().on_click(see_all()))
                    .collect();
                div()
                    .mt(px(12.))
                    .flex()
                    .gap(px(8.))
                    .w_full()
                    .aspect_ratio(8. / 3.)
                    .child(first)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .w(gpui::relative(1. / 3.))
                            .flex_none()
                            .h_full()
                            .children(rest),
                    )
                    .into_any_element()
            }
            // `grid-cols-2`: one picture takes half the width.
            n => div()
                .mt(px(12.))
                .grid()
                .grid_cols(2)
                .gap(px(8.))
                .children(
                    (0..n).map(|i| shot(i).w_full().aspect_ratio(16. / 9.).on_click(see_all())),
                )
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .px(px(12.))
            .child(head)
            .child(body)
    }
}

/// A card's title: 16 px semibold.
fn card_title(label: impl Into<SharedString>) -> Div {
    ui::text(16., FontWeight::SEMIBOLD, ink::FULL).child(label.into())
}
