//! Community links: the About dialog shows the credits, and the home screen's community card
//! closes for the run.

use easypdf_ui_egui::EasyPdfApp;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

fn harness(setup: impl FnOnce(&mut EasyPdfApp) + 'static) -> Harness<'static, EasyPdfApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            setup(&mut app);
            app
        }
    });
    h.run_steps(4);
    h
}

#[test]
fn home_community_card_closes_for_this_run() {
    let mut h = harness(|_| {});
    h.get_by_role_and_label(egui::accesskit::Role::Group, "easyPDF by Massimo Bertolucci");
    h.get_by_role_and_label(egui::accesskit::Role::Group, "easyPDF by Massimo Bertolucci").get_by_label("Close").click();
    h.run_steps(2);
    assert!(h.state().community_card_closed);
    assert!(h.query_by_label("easyPDF by Massimo Bertolucci").is_none());
    assert!(h.query_by_label("Discord").is_none());
    // Not remembered: a fresh app shows the card again.
    assert!(!crate::control::new_app().community_card_closed);
}

#[test]
fn about_dialog_shows_easypdf_links_without_upstream_credits() {
    let mut h = harness(|app| app.set_option(&egui::Context::default(), "dialog", "about").unwrap());
    h.run_steps(4);
    for link in easypdf_engine::links::LINKS {
        assert!(h.query_all_by_label(link.label).count() >= 1, "missing {}", link.label);
    }
    assert!(h.query_by_label("Discord").is_none());
}
