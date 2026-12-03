//! The few line icons of the shell (24 px grid, stroke 2, as the PNeX icons).

use dioxus::prelude::*;

#[component]
fn Icon(class: String, d: &'static str) -> Element {
    rsx! {
        svg {
            class,
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            "stroke-width": "2",
            "stroke-linecap": "round",
            "stroke-linejoin": "round",
            "aria-hidden": "true",
            path { d }
        }
    }
}

#[component]
pub fn Home(class: String) -> Element {
    rsx! { Icon { class, d: "M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z" } }
}

#[component]
pub fn Compass(class: String) -> Element {
    rsx! { Icon { class, d: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zm3.5-12.5-2 5-5 2 2-5z" } }
}

#[component]
pub fn Menu(class: String) -> Element {
    rsx! { Icon { class, d: "M4 6h16M4 12h16M4 18h16" } }
}

#[component]
pub fn X(class: String) -> Element {
    rsx! { Icon { class, d: "M18 6 6 18M6 6l12 12" } }
}

#[component]
pub fn Book(class: String) -> Element {
    rsx! { Icon { class, d: "M4 19.5A2.5 2.5 0 0 1 6.5 17H20V3H6.5A2.5 2.5 0 0 0 4 5.5zM4 19.5A2.5 2.5 0 0 0 6.5 22H20v-5" } }
}

#[component]
pub fn ChevronRight(class: String) -> Element {
    rsx! { Icon { class, d: "m9 18 6-6-6-6" } }
}
