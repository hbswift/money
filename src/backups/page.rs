//! The Backups page.
use rune::{Cx, El};
use rune_kit::Kit;
use crate::app::App;
use crate::ui::{Screen, TopBar, page};

pub fn view(_s: &App, _cx: &mut Cx<App>, k: &Kit, _layer: &mut Vec<El>) -> Screen {
    TopBar::new("Backups").over(page(k, "backups", []))
}

pub fn mac_line(_s: &App, k: &Kit) -> El {
    rune::text("On this Mac").font(k.ty.ui)
}
