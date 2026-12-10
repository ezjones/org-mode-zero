//! The app's asset source: the picker's icons embedded here, then gpui-kit's bundled icons.
//! Fonts are compiled in (see `fonts.rs`).
use gpui_kit::assets::{icon_assets, Assets};
use gpui_kit::AssetSource;
use std::borrow::Cow;

icon_assets!(pub(crate) PickerIcons, [Scroll, Feather, Bookmark, Clock, Flag, Tag, Archive, Briefcase, Pen, Lightbulb, Brain, Target, Rocket, Trophy, Music, Camera, Image, House, Users, Mail, MessageCircle, Code, FlaskConical, GraduationCap, Leaf, Coffee, ListTodo]);
// Chrome icons the kit's default set lacks (sidebar header).
// Also the top bar (split, outline).
icon_assets!(pub(crate) ChromeIcons, [ChevronsDownUp, Hash, Columns2, ListTree]);

#[derive(Clone, Copy, Debug, Default)]
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        if let Some(b) = PickerIcons.load(path)? {
            return Ok(Some(b));
        }
        if let Some(b) = ChromeIcons.load(path)? {
            return Ok(Some(b));
        }
        Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui_kit::Result<Vec<gpui_kit::SharedString>> {
        let mut v = PickerIcons.list(path)?;
        v.extend(ChromeIcons.list(path)?);
        v.extend(Assets.list(path)?);
        Ok(v)
    }
}

pub fn assets() -> AppAssets {
    AppAssets
}
