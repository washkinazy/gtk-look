use gtk::{pango, prelude::*};

/// Keep the selected label the same width as the choice changes.
pub fn new(items: &[&str], width_chars: i32) -> gtk::DropDown {
    let dropdown = gtk::DropDown::from_strings(items);
    dropdown.set_factory(Some(&label_factory(Some(width_chars))));
    dropdown.set_list_factory(Some(&label_factory(None)));
    dropdown
}

fn label_factory(width_chars: Option<i32>) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::builder().xalign(0.0).build();
        if let Some(width) = width_chars {
            label.set_width_chars(width);
            label.set_max_width_chars(width);
            label.set_ellipsize(pango::EllipsizeMode::End);
        }
        item.set_child(Some(&label));
    });
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        if let (Some(label), Some(value)) = (
            item.child().and_downcast::<gtk::Label>(),
            item.item().and_downcast::<gtk::StringObject>(),
        ) {
            label.set_text(&value.string());
            if width_chars.is_some() {
                label.set_tooltip_text(Some(&value.string()));
            }
        }
    });
    factory
}
