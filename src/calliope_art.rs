//! Shared with BubbleView. Exported at 192 × 192 from pickforge_brand 60a2bb40
//! using ForgeFennec(character: caliope, compact: true, animate: false). The listening
//! export omits the eyes so the native meter can draw them at display scale.

use crate::overlay_draw::VisualMode;
use gtk4::{cairo, gdk, glib, prelude::*};
use std::cell::OnceCell;

#[derive(Default)]
pub struct Portraits {
    listening: OnceCell<Option<cairo::ImageSurface>>,
    thinking: OnceCell<Option<cairo::ImageSurface>>,
    success: OnceCell<Option<cairo::ImageSurface>>,
    attention: OnceCell<Option<cairo::ImageSurface>>,
}

impl Portraits {
    pub fn get(&self, mode: VisualMode) -> Option<&cairo::ImageSurface> {
        macro_rules! portrait {
            ($pose:ident) => {
                self.$pose
                    .get_or_init(|| {
                        decode(include_bytes!(concat!(
                            "../mobile/android/app/src/main/res/drawable-nodpi/caliope_",
                            stringify!($pose),
                            ".png"
                        )))
                    })
                    .as_ref()
            };
        }
        match mode {
            VisualMode::Listening { .. } => portrait!(listening),
            VisualMode::Thinking { .. } => portrait!(thinking),
            VisualMode::Ready { .. } => portrait!(success),
            VisualMode::Notice => portrait!(attention),
            VisualMode::Hidden => None,
        }
    }
}

fn decode(png: &'static [u8]) -> Option<cairo::ImageSurface> {
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from_static(png)).ok()?;
    let mut surface =
        cairo::ImageSurface::create(cairo::Format::ARgb32, texture.width(), texture.height())
            .ok()?;
    let stride = surface.stride() as usize;
    texture.download(&mut surface.data().ok()?, stride);
    Some(surface)
}
