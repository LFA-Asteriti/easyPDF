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
    impl Tokens {
        pub fn get(ctx: &egui::Context) -> Self {
            let style = ctx.global_style();
            let v = &style.visuals;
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
        egui::Modal::new(Id::unique(name)).show(ctx, build)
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
    if logged_in {
        if ui.small_button(tl!("Notifications")).clicked() {
            return Some(Action::Page(ConnectedPage::Notifications));
        }
        if ui.small_button(tl!("Shared documents")).clicked() {
            return Some(Action::Page(ConnectedPage::SharedDocuments));
        }
        if share && ui.small_button(tl!("Share")).clicked() {
            return Some(Action::Share);
        }
    }
    if logout && ui.small_button(tl!("Log out")).clicked() {
        return Some(Action::Logout);
    }
    None
}
pub(crate) fn page(app: &mut EasyPdfApp, ui: &mut egui::Ui) -> bool {
    if !app.preferences_page && app.connected_page.is_none() {
        return false;
    }
    let t = Tokens::get(ui.ctx());
    egui::ScrollArea::vertical().id_salt("easypdf-portal").show(ui, |ui| {
        if let Some(page) = app.connected_page {
            if connected::connected_page_body(ui, app, page, &t) {
                app.connected_page = None;
            }
            return;
        }
        ui.heading(tl!("Preferences"));
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                (PreferencesTab::General, tl!("General")),
                (PreferencesTab::Account, tl!("Account and organization")),
                (PreferencesTab::Covers, tl!("Cover kits")),
                (PreferencesTab::Ai, tl!("AI providers")),
            ] {
                if ui.selectable_value(&mut app.connected.tab, tab, label).clicked()
                    && tab == PreferencesTab::Covers
                    && app.connected.snapshot.is_some()
                {
                    app.connected_send(connected::Command::Refresh);
                }
            }
        });
        ui.separator();
        if app.connected.tab == PreferencesTab::General {
            ui.label(format!("easyPDF {}", env!("CARGO_PKG_VERSION")));
            #[cfg(not(target_arch = "wasm32"))]
            if ui.button(tl!("Check for updates…")).clicked() {
                app.check_for_updates();
            }

            if ui.button(tl!("General settings")).clicked() {
                app.open_preferences();
            }
            if ui.button(tl!("Close")).clicked() {
                app.preferences_page = false;
            }
        } else if connected::preferences_body(ui, app, &t) {
            app.preferences_page = false;
        }
    });
    true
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
