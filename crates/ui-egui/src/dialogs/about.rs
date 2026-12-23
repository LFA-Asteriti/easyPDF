//! Help ▸ About: the framework's hosted About dialog over the app's info and the baked credits.

use craft::behavior::IconId;
use craft::ui::patterns::form_dialogs::{AboutImage, AboutInfo, AboutLink, AboutTab, HostedAbout};

use crate::EasyPdfApp;

const MARK: &[u8] = include_bytes!("../../../../assets/app-icon/easypdf.svg");

fn info() -> AboutInfo {
    let info = AboutInfo::new(
        "easyPDF",
        tl!("A clean-room, open-source PDF application written in Rust. MIT OR Apache-2.0."),
        easypdf_engine::build_info::version(),
    )
    .mark(AboutImage::svg("easyPDF", MARK))
    .built_with("Rendering: hayro (bootstrap) · UI: egui · Icons: Lucide (ISC) · Fonts: Inter, JetBrains Mono, Dancing Script (OFL)");
    info.links(easypdf_engine::links::LINKS.iter().map(|l| {
        let label = tl!(l.label);
        AboutLink::new(label.to_string(), l.url).icon(IconId::new(l.icon))
    }))
}

impl EasyPdfApp {
    /// Opens the About window on `tab` (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self, tab: AboutTab) {
        crate::dialogs::host::open(self, HostedAbout::new(info(), Default::default()).tab(tab));
    }

    /// Opens the link the user activated in the About window, the way the `help.*` link commands do.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        let Some(url) = self.dialogs.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) else {
            return;
        };
        self.open_url(&self.portal_link(&url));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn about_community_links_keep_their_icons_and_destinations() {
        let info = super::info();
        assert_eq!(info.links.len(), easypdf_engine::links::LINKS.len());
        for (shown, expected) in info.links.iter().zip(easypdf_engine::links::LINKS) {
            assert_eq!(shown.url, expected.url);
            assert_eq!(shown.icon, Some(craft::behavior::IconId::new(expected.icon)));
        }
    }
}
