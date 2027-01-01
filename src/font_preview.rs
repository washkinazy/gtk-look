use gtk::{pango, prelude::*};

pub struct FontSamples {
    interface: gtk::Label,
    document: gtk::Label,
    monospace: gtk::Label,
}

impl FontSamples {
    pub fn new() -> Self {
        Self {
            interface: sample("The quick brown fox jumps over the lazy dog."),
            document: sample(
                "Soft light filled the studio. The colors looked different by morning.",
            ),
            monospace: sample("0123456789  ABC abc\nlet theme = \"GTK Look\";"),
        }
    }

    pub fn attach(&self, grid: &gtk::Grid, first_row: i32, pickers: [gtk::Box; 3]) {
        for (offset, (picker, sample)) in pickers
            .into_iter()
            .zip([&self.interface, &self.document, &self.monospace])
            .enumerate()
        {
            picker.add_css_class("swatch-preview-surface");
            picker.add_css_class("swatch-font-row");
            picker.set_valign(gtk::Align::Start);
            grid.attach(&picker, 0, first_row + offset as i32, 1, 1);
            grid.attach(sample, 1, first_row + offset as i32, 1, 1);
        }
    }

    pub fn update(&self, fonts: [Option<&str>; 3], scale: f64) {
        let [interface, document, monospace] = fonts;
        set_font(&self.interface, interface, scale);
        set_font(&self.document, document, scale);
        let monospace = monospace
            .filter(|font| !font.is_empty())
            .unwrap_or("Monospace");
        set_font(&self.monospace, Some(monospace), scale);
    }
}

fn sample(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .css_classes(["swatch-preview-surface", "swatch-font-row"])
        .build()
}

fn set_font(label: &gtk::Label, font: Option<&str>, scale: f64) {
    let attributes = pango::AttrList::new();
    if let Some(font) = font {
        attributes.insert(pango::AttrFontDesc::new(
            &pango::FontDescription::from_string(font),
        ));
    }
    if scale.is_finite() && scale > 0.0 && scale != 1.0 {
        attributes.insert(pango::AttrFloat::new_scale(scale));
    }
    label.set_attributes(Some(&attributes));
}
