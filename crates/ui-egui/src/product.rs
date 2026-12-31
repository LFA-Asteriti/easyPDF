//! easyPDF-specific portal screens on the shared desktop and browser shell.
use crate::{
    EasyPdfApp,
    connected::{self, ConnectedPage, PreferencesTab},
};
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _};
use craft::ui::pickers::Select;
use easypdf_engine::Edit;
use egui::{Align, Layout};
use theme::Tokens;

#[derive(Clone, Copy)]
pub(crate) enum Dialog {
    Covers,
    Ai,
}

#[derive(Default)]
struct Pending {
    close: bool,
    cover_now: bool,
    pick_cover: Option<crate::FilePurpose>,
}

pub(crate) mod theme {
    use egui::{Color32, FontId};
    pub struct Tokens {
        pub accent: Color32,
        pub text: Color32,
        pub text_muted: Color32,
        pub card: Color32,
        pub border: Color32,
    }
    pub(super) fn visuals(ctx: &egui::Context) -> egui::Visuals {
        let dark = craft::ui::runtime::env::Env::of_root(ctx).view().mode() == craft::theme::Mode::Dark;
        let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
        let rgb = Color32::from_rgb;
        v.panel_fill = if dark { rgb(38, 38, 43) } else { Color32::WHITE };
        v.text_edit_bg_color = Some(if dark { rgb(27, 27, 31) } else { rgb(246, 248, 251) });
        v.override_text_color = Some(if dark { rgb(236, 237, 242) } else { rgb(34, 37, 44) });
        v.weak_text_color = Some(if dark { rgb(184, 190, 201) } else { rgb(86, 96, 110) });
        v.hyperlink_color = if dark { rgb(128, 204, 248) } else { rgb(15, 86, 184) };
        v.selection.bg_fill = if dark { rgb(39, 77, 115) } else { rgb(212, 232, 255) };
        v.selection.stroke.color = v.text_color();
        v
    }

    pub(super) fn style(ui: &mut egui::Ui) {
        *ui.visuals_mut() = visuals(ui.ctx());
        let spacing = ui.spacing_mut();
        spacing.item_spacing = egui::vec2(10.0, 10.0);
        spacing.interact_size.y = 30.0;
        spacing.button_padding = egui::vec2(12.0, 6.0);
    }

    impl Tokens {
        pub fn get(ctx: &egui::Context) -> Self {
            let v = &visuals(ctx);
            Self {
                accent: v.hyperlink_color,
                text: v.text_color(),
                text_muted: v.weak_text_color(),
                card: v.panel_fill,
                border: v.widgets.noninteractive.bg_stroke.color,
            }
        }
    }
    pub fn semibold(size: f32) -> FontId {
        FontId::proportional(size)
    }
}
pub(crate) mod widgets {
    use egui::{Id, Response, Ui};
    pub fn pill_button(ui: &mut Ui, label: impl Into<egui::WidgetText>, primary: bool) -> Response {
        let button = egui::Button::new(label.into()).corner_radius(14.0);
        ui.add(if primary { button.fill(ui.visuals().selection.bg_fill) } else { button })
    }
    pub fn show_modal<T>(ctx: &egui::Context, name: &str, build: impl FnOnce(&mut Ui) -> T) -> egui::ModalResponse<T> {
        let frame = egui::Frame::window(&ctx.global_style()).fill(super::theme::visuals(ctx).panel_fill).inner_margin(18);
        egui::Modal::new(Id::unique(name)).frame(frame).show(ctx, |ui| {
            super::theme::style(ui);
            build(ui)
        })
    }
    pub fn password_line(ui: &mut Ui, text: &mut String, id: Id, placeholder: &str, width: f32) {
        let mut visible = ui.data(|d| d.get_temp::<bool>(id).unwrap_or_default());
        ui.horizontal(|ui| {
            let width = width.min((ui.available_width() - 45.0).max(64.0));
            ui.add(egui::TextEdit::singleline(text).id(id.with("text")).password(!visible).hint_text(placeholder).desired_width(width));
            if ui.button(if visible { "◉" } else { "◎" }).on_hover_text(tl!("Show password")).clicked() {
                visible = !visible;
                ui.data_mut(|d| d.insert_temp(id, visible));
            }
        });
    }
}
pub(crate) enum Action {
    Page(ConnectedPage),
    Share,
    Logout,
}
impl Action {
    pub fn run(self, app: &mut EasyPdfApp) {
        match self {
            Self::Page(page) => {
                app.preferences_page = false;
                app.connected_page = Some(page);
                app.connected_send(connected::Command::Refresh);
            }
            Self::Share => app.open_share_dialog(),
            Self::Logout => {
                if let Some(logout) = app.web_logout.as_mut() {
                    logout();
                }
            }
        }
    }
}
pub(crate) fn actions(ui: &mut egui::Ui, logged_in: bool, share: bool, logout: bool) -> Option<Action> {
    // Use the same height, baselines and hit areas as the shell title bar.
    let button = |ui: &mut egui::Ui, label: &'static str| {
        craft::ui::buttons::Button::new(label).variant(craft::theme::Variant::GHOST).show(ui).response.clicked()
    };
    if logged_in {
        if button(ui, tl!("Notifications")) {
            return Some(Action::Page(ConnectedPage::Notifications));
        }
        if button(ui, tl!("Shared documents")) {
            return Some(Action::Page(ConnectedPage::SharedDocuments));
        }
        if share && button(ui, tl!("Share")) {
            return Some(Action::Share);
        }
    }
    if logout && button(ui, tl!("Log out")) {
        return Some(Action::Logout);
    }
    None
}
pub(crate) fn page(app: &mut EasyPdfApp, ui: &mut egui::Ui) -> bool {
    if !app.preferences_page && app.connected_page.is_none() {
        return false;
    }
    let t = Tokens::get(ui.ctx());
    let id = (app.connected_page.map(|page| page as u8), app.connected.tab as u8);
    egui::ScrollArea::vertical().id_salt(("easypdf-portal", id)).show(ui, |ui| {
        theme::style(ui);
        let margin = if ui.available_width() < 620.0 { 12 } else { 28 };
        egui::Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(1120.0));
            egui::Frame::new()
                .fill(t.card)
                .stroke(egui::Stroke::new(1.0, t.border))
                .corner_radius(10)
                .inner_margin(if margin == 12 { 12 } else { 22 })
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    portal_body(app, ui, &t);
                });
        });
    });
    true
}

fn portal_body(app: &mut EasyPdfApp, ui: &mut egui::Ui, t: &Tokens) {
    if let Some(page) = app.connected_page {
        if connected::connected_page_body(ui, app, page, t) {
            app.connected_page = None;
        }
        return;
    }
    ui.label(egui::RichText::new(tl!("Preferences")).size(21.0).strong());
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (PreferencesTab::General, tl!("General")),
            (PreferencesTab::Account, tl!("Account and organization")),
            (PreferencesTab::Covers, tl!("Cover kits")),
            (PreferencesTab::Ai, tl!("AI providers")),
        ] {
            if ui.selectable_value(&mut app.connected.tab, tab, label).clicked() && tab == PreferencesTab::Covers && app.connected.snapshot.is_some()
            {
                app.connected_send(connected::Command::Refresh);
            }
        }
    });
    ui.separator();
    if app.connected.tab == PreferencesTab::General {
        general(app, ui);
        if widgets::pill_button(ui, tl!("Close"), false).clicked() {
            app.preferences_page = false;
        }
    } else if connected::preferences_body(ui, app, t) {
        app.preferences_page = false;
    }
}

fn general(app: &mut EasyPdfApp, ui: &mut egui::Ui) {
    use crate::i18n::{self, Lang};
    use craft::theme::ModeChoice;
    ui.strong(tl!("General & Interface"));
    ui.horizontal_wrapped(|ui| {
        ui.label(tl!("Interface language"));
        let ctx = ui.ctx().clone();
        let name = |l: Lang| l.picker_name(|text| crate::dialogs::preferences::picker_text_is_drawable(&ctx, text));
        let mut languages = vec![Entry::new(i18n::AUTO.to_owned(), tl!("Auto"))];
        languages.extend(Lang::for_picker_by(name).into_iter().map(|lang| Entry::new(lang.code().to_owned(), name(lang))));
        let before = app.language.clone();
        Select::new(tl!("Interface language"), Bind::bound(&mut app.language), &languages).show(ui);
        if app.language != before {
            i18n::set_current(Lang::from_pref(&app.language));
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tl!("Interface size"));
        let mut scales = vec![Entry::new(None, tl!("Auto"))];
        let mut selected = None;
        for percent in crate::ui_scale::PRESETS {
            if app.ui_scale.is_some_and(|f| crate::ui_scale::percent(f) == u32::from(percent)) {
                selected = Some(percent);
            }
            scales.push(Entry::new(Some(percent), format!("{percent}%")));
        }
        let before = selected;
        Select::new(tl!("Interface size"), Bind::bound(&mut selected), &scales).show(ui);
        if selected != before {
            app.ui_scale = selected.map(|percent| f32::from(percent) / 100.0);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tl!("Tools panel side"));
        let mut right = crate::side_panels::tools_on_right(app);
        let old = right;
        ui.selectable_value(&mut right, false, tl!("Left"));
        ui.selectable_value(&mut right, true, tl!("Right"));
        if old != right
            && let Err(error) = crate::side_panels::set_tools_on_right(app, right)
        {
            app.notify(error);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(tl!("Display theme"));
        for (mode, label) in
            [(ModeChoice::System, tl!("Use system setting")), (ModeChoice::Light, tl!("Light gray")), (ModeChoice::Dark, tl!("Dark gray"))]
        {
            if ui.selectable_label(app.theme_preference == mode, label).clicked() {
                app.set_theme_preference(mode);
            }
        }
    });
    if widgets::pill_button(ui, tl!("All settings"), false).clicked() {
        app.open_preferences();
    }
    ui.separator();
    ui.strong(format!("easyPDF {}", env!("CARGO_PKG_VERSION")));
    #[cfg(not(target_arch = "wasm32"))]
    {
        Checkbox::new(Bind::bound(&mut app.update_check_at_start)).label(tl!("Check for updates when easyPDF starts")).show(ui);
        ui.horizontal_wrapped(|ui| {
            if widgets::pill_button(ui, tl!("Check for updates"), true).clicked() {
                app.check_for_updates();
            }
            app.rollback_ui(ui);
        });
    }
}
pub(crate) fn show(app: &mut EasyPdfApp, ctx: &egui::Context) {
    let id = egui::Id::unique("easyPDF-recommend");
    if let Some((target, at)) = ctx.data(|d| d.get_temp::<(&'static str, egui::Pos2)>(id)) {
        egui::Popup::new(id, ctx.clone(), at, egui::LayerId::background()).open_memory(None).show(|ui| {
            let yes = app.recommended_tools.iter().any(|k| k == target);
            let label = if yes { tl!("Remove from Recommended tools") } else { tl!("Add to Recommended tools") };
            if ui.button(label).clicked() {
                if yes {
                    app.recommended_tools.retain(|id| id != target);
                } else {
                    app.recommended_tools.push(target.to_owned());
                }
                changed_recommendations(app);
                ui.close();
            }
        });
    }
    connected::sharing_modal(ctx, app);
    let Some(which) = app.product_dialog else { return };
    let mut req = Pending::default();
    let modal = widgets::show_modal(ctx, "easyPDF-document-action", |ui| {
        ui.set_width((ctx.content_rect().width() - 60.0).clamp(160.0, 720.0));
        match which {
            Dialog::Ai => req.close = connected::ai_dialog_body(ui, app, &Tokens::get(ctx)),
            Dialog::Covers => {
                dialog_covers(ui, app, &mut req);
            }
        }
    });
    if let Some(purpose) = req.pick_cover.take() {
        app.pick_files(purpose, false);
    }
    if req.cover_now {
        let selected = app.cover_draft.target;
        let unchanged = selected.is_some_and(|id| {
            app.active_ids().is_some_and(|(_, active)| active == id)
                && app.session.get(id).is_some_and(|doc| doc.edit_generation() == app.cover_draft.generation)
        });
        if !unchanged {
            app.notify_tr("The document changed while the dialog was open, so nothing was changed.");
            req.close = false;
        } else if app.apply_edit(ctx, Edit::ApplyCovers { front: app.cover_draft.front.clone(), back: app.cover_draft.back.clone() }) {
            let draft = std::mem::take(&mut app.cover_draft);
            if draft.save_as_kit {
                app.connected_send(crate::connected::Command::SaveCoverKit {
                    name: draft.kit_name.trim().to_owned(),
                    make_default: draft.make_default,
                    front_name: draft.front.as_ref().map(|cover| cover.name.clone()),
                    front: draft.front.as_ref().map(|cover| cover.bytes.as_ref().clone()),
                    back_name: draft.back.as_ref().map(|cover| cover.name.clone()),
                    back: draft.back.as_ref().map(|cover| cover.bytes.as_ref().clone()),
                });
            }
        } else {
            req.close = false;
        }
    }
    if req.close || modal.should_close() {
        app.product_dialog = None;
    }
}
fn dialog_covers(ui: &mut egui::Ui, app: &mut EasyPdfApp, req: &mut Pending) -> bool {
    let t = Tokens::get(ui.ctx());
    ui.label(egui::RichText::new(tl!("Apply covers")).font(theme::semibold(18.0)));
    ui.label(tl!("Insert every front-cover page before the document and every back-cover page after it."));
    if let Some(snapshot) = app.connected.snapshot.as_ref()
        && !snapshot.cover_kits.is_empty()
    {
        let entries: Vec<_> = snapshot.cover_kits.iter().map(|kit| Entry::new(Some(kit.id), kit.name.clone())).collect();
        let load = Select::new(tl!("Choose a cover kit"), Bind::given(app.cover_draft.selected_kit), &entries)
            .placeholder(tl!("Choose a cover kit"))
            .show(ui)
            .events
            .committed()
            .copied()
            .flatten();
        if let Some(id) = load {
            app.cover_draft.front = None;
            app.cover_draft.back = None;
            app.cover_draft.selected_kit = Some(id);
            app.connected_send(crate::connected::Command::LoadCoverKit { id });
        }
        if app.connected.busy {
            ui.spinner();
        }
    }
    ui.add_space(12.0);
    for (purpose, label, name) in [
        (crate::FilePurpose::CoverFront, tl!("Front cover"), app.cover_draft.front.as_ref().map(|cover| cover.name.clone())),
        (crate::FilePurpose::CoverBack, tl!("Back cover"), app.cover_draft.back.as_ref().map(|cover| cover.name.clone())),
    ] {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new(label).font(theme::semibold(14.0)));
                    ui.label(egui::RichText::new(name.unwrap_or_else(|| tl!("Not selected").to_owned())).color(t.text_muted));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::pill_button(ui, tl!("Choose PDF…"), false).clicked() {
                        req.pick_cover = Some(purpose);
                    }
                });
            });
        });
        ui.add_space(8.0);
    }
    let may_save_kit = app.connected.snapshot.as_ref().is_some_and(|snapshot| snapshot.account.can_manage);
    if may_save_kit && app.cover_draft.selected_kit.is_none() && (app.cover_draft.front.is_some() || app.cover_draft.back.is_some()) {
        Checkbox::new(Bind::bound(&mut app.cover_draft.save_as_kit)).label(tl!("Save these covers as a kit")).show(ui);
        if app.cover_draft.save_as_kit {
            ui.add(egui::TextEdit::singleline(&mut app.cover_draft.kit_name).hint_text(tl!("Cover kit name")));
            Checkbox::new(Bind::bound(&mut app.cover_draft.make_default)).label(tl!("Use as default cover kit")).show(ui);
        }
    }
    ui.label(egui::RichText::new(tl!("The covers are applied as one undoable change.")).color(t.text_muted));
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        let ready = (app.cover_draft.front.is_some() || app.cover_draft.back.is_some())
            && (!app.cover_draft.save_as_kit || !app.cover_draft.kit_name.trim().is_empty())
            && !app.connected.busy;
        if ui.add_enabled_ui(ready, |ui| widgets::pill_button(ui, tl!("Apply covers"), true)).inner.clicked() {
            req.cover_now = true;
            req.close = true;
        }
        if widgets::pill_button(ui, tl!("Cancel"), false).clicked() {
            req.close = true;
        }
    });
    false
}

pub(crate) fn recommend_menu(ui: &egui::Ui, target: &'static str, at: egui::Pos2) {
    let id = egui::Id::unique("easyPDF-recommend");
    ui.ctx().data_mut(|d| d.insert_temp(id, (target, at)));
    egui::Popup::open_id(ui.ctx(), id);
}
pub(crate) fn changed_recommendations(app: &mut EasyPdfApp) {
    if let Some(cb) = app.recommended_tools_changed.as_mut() {
        cb(app.recommended_tools.clone());
    }
    app.save_settings();
}
