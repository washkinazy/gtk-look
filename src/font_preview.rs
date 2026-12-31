use gtk::{pango, prelude::*};

pub struct FontSamples {
    document: gtk::Label,
    monospace: gtk::Label,
}

impl FontSamples {
    pub fn new() -> Self {
        Self {
            document: sample(
                "Soft light filled the studio. The colors looked different by morning.",
            ),
            monospace: sample("0123456789  ABC abc\nlet theme = \"Swatch\";"),
        }
    }

    pub fn panel(&self, document: gtk::Box, monospace: gtk::Box) -> gtk::Grid {
        let grid = gtk::Grid::builder()
            .column_homogeneous(true)
            .column_spacing(16)
            .row_spacing(12)
            .build();
        for (row, (control, sample)) in [(&document, &self.document), (&monospace, &self.monospace)]
            .into_iter()
            .enumerate()
        {
            control.add_css_class("swatch-preview-surface");
            control.set_valign(gtk::Align::Start);
            grid.attach(control, 0, row as i32, 1, 1);
            grid.attach(sample, 1, row as i32, 1, 1);
        }
        grid
    }

    pub fn update(&self, document: Option<&str>, monospace: Option<&str>, scale: f64) {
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
        .css_classes(["swatch-preview-surface"])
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
