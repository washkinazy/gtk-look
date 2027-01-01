use std::cell::RefCell;

use gtk::{gdk, glib, prelude::*};

use crate::cursor_assets::{self, CursorImage};

const DEFAULT_SIZE: u32 = 24;
const MAX_SAMPLE_SIZE: u32 = 72;
const SHAPES: [(&str, &[&str]); 4] = [
    ("Arrow", &["default", "left_ptr", "arrow"]),
    ("Text", &["text", "xterm"]),
    ("Link", &["pointer", "hand2", "hand1"]),
    (
        "Resize",
        &["ew-resize", "sb_h_double_arrow", "h_double_arrow"],
    ),
];

pub struct CursorPreview {
    pub widget: gtk::Box,
    pictures: [gtk::Image; SHAPES.len()],
    caption: gtk::Label,
    last: RefCell<Option<(String, u32)>>,
}

impl CursorPreview {
    pub fn new() -> Self {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .valign(gtk::Align::Start)
            .css_classes(["swatch-preview-surface"])
            .build();
        let strip = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(6)
            .row_spacing(4)
            .build();
        let pictures = std::array::from_fn(|column| {
            let (name, _) = SHAPES[column];
            let column = column as i32;
            let picture = gtk::Image::builder()
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .build();
            picture.update_property(&[gtk::accessible::Property::Label(name)]);
            let label = gtk::Label::new(Some(name));
            label.add_css_class("caption");
            strip.attach(&picture, column, 0, 1, 1);
            strip.attach(&label, column, 1, 1, 1);
            picture
        });
        let caption = gtk::Label::builder().xalign(0.0).wrap(true).build();
        caption.add_css_class("dim-label");
        caption.add_css_class("caption");
        widget.append(&strip);
        widget.append(&caption);
        Self {
            widget,
            pictures,
            caption,
            last: RefCell::new(None),
        }
    }

    pub fn update(&self, theme: Option<&str>, size: Option<u32>) {
        let desktop = gtk::Settings::default();
        let desktop_theme = desktop
            .as_ref()
            .and_then(|settings| settings.gtk_cursor_theme_name());
        let theme = theme
            .filter(|name| !name.is_empty())
            .or(desktop_theme.as_deref())
            .unwrap_or("default");
        let size = size
            .filter(|size| *size > 0)
            .or_else(|| {
                desktop
                    .as_ref()
                    .and_then(|settings| u32::try_from(settings.gtk_cursor_theme_size()).ok())
                    .filter(|size| *size > 0)
            })
            .unwrap_or(DEFAULT_SIZE);
        let current = Some((theme.to_owned(), size));
        if *self.last.borrow() == current {
            return;
        }
        self.last.replace(current);

        let sample_size = size.min(MAX_SAMPLE_SIZE);
        let mut available = 0;
        for (picture, (_, aliases)) in self.pictures.iter().zip(SHAPES) {
            let frame = aliases
                .iter()
                .find_map(|shape| cursor_assets::load(theme, shape, sample_size));
            if let Some(frame) = frame {
                let (texture, hotspot_x, hotspot_y) = texture(frame, sample_size);
                picture.set_pixel_size(texture.width().max(texture.height()));
                picture.set_size_request(texture.width(), texture.height().max(30));
                picture.set_paintable(Some(&texture));
                let cursor = gdk::Cursor::from_texture(&texture, hotspot_x, hotspot_y, None);
                picture.set_cursor(Some(&cursor));
                available += 1;
            } else {
                picture.set_paintable(gdk::Paintable::NONE);
                picture.set_cursor(None);
                picture.set_pixel_size(-1);
                picture.set_size_request(16, 30);
            }
        }

        let caption = if available == 0 {
            "Cursor images unavailable for this theme.".to_owned()
        } else if size > MAX_SAMPLE_SIZE {
            format!("{size} px selected · samples shown at {sample_size} px")
        } else if available < SHAPES.len() {
            format!("{size} px · Some cursor shapes are unavailable.")
        } else {
            format!("{size} px · Hover over a sample")
        };
        self.caption.set_text(&caption);
    }
}

fn texture(image: CursorImage, size: u32) -> (gdk::MemoryTexture, i32, i32) {
    let factor = (f64::from(size) / f64::from(image.nominal_size))
        .min(f64::from(MAX_SAMPLE_SIZE) / f64::from(image.width.max(image.height)));
    let width = (f64::from(image.width) * factor).round().max(1.0) as u32;
    let height = (f64::from(image.height) * factor).round().max(1.0) as u32;
    let hotspot_x = (image.hotspot_x * width / image.width).min(width - 1) as i32;
    let hotspot_y = (image.hotspot_y * height / image.height).min(height - 1) as i32;
    let pixels = if width == image.width && height == image.height {
        image.pixels
    } else {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let source_y = y * image.height / height;
                let source_x = x * image.width / width;
                let offset = ((source_y * image.width + source_x) * 4) as usize;
                pixels.extend_from_slice(&image.pixels[offset..offset + 4]);
            }
        }
        pixels
    };
    (
        gdk::MemoryTexture::new(
            width as i32,
            height as i32,
            gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &glib::Bytes::from_owned(pixels),
            width as usize * 4,
        ),
        hotspot_x,
        hotspot_y,
    )
}
