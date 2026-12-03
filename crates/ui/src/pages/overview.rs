use dioxus::prelude::*;
use dioxus_i18n::t;

use super::PageHeader;
use crate::app::Route;
use crate::{api, ui};

/// The state of the server and the tools of the dashboard.
#[component]
pub fn Overview() -> Element {
    let alive = use_resource(|| async { api::get(&api::origin(), "/v1/place?ids=").await.is_ok() });
    rsx! {
        PageHeader { title: t!("overview-title") }
        p { class: "mb-6 max-w-2xl text-sm text-slate", {t!("overview-intro")} }
        div { class: "mb-6 flex items-center justify-between px-4 py-3 {ui::PANEL}",
            span { class: "text-sm font-medium text-ink", {t!("overview-server")} }
            match alive() {
                None => rsx! { ui::StateMark { state: ui::State::Idle, label: "…" } },
                Some(true) => rsx! { ui::StateMark { state: ui::State::Ok, label: t!("overview-server-ok") } },
                Some(false) => rsx! { ui::StateMark { state: ui::State::Alarm, label: t!("overview-server-down") } },
            }
        }
        h2 { class: "mb-3 text-lg font-semibold text-ink", {t!("overview-tools")} }
        div { class: "divide-y divide-line {ui::PANEL}",
            Tool { to: Route::Search {}, title: t!("nav-search"), text: t!("overview-tool-search"), pelias: "pelias/leaflet-plugin" }
            Tool { to: Route::Compare {}, title: t!("nav-compare"), text: t!("overview-tool-compare"), pelias: "pelias/compare" }
            Tool { to: Route::ApiDoc {}, title: t!("nav-api"), text: t!("overview-tool-api"), pelias: "pelias/api /v1" }
        }
        p { class: "mt-4 text-sm text-slate", {t!("overview-coming")} }
    }
}

#[component]
fn Tool(to: Route, title: String, text: String, pelias: &'static str) -> Element {
    rsx! {
        Link { to, class: "flex flex-col gap-1 px-4 py-3 hover:bg-gray-50 sm:flex-row sm:items-center sm:justify-between",
            div {
                div { class: "text-sm font-medium text-signal", "{title}" }
                div { class: "text-sm text-slate", "{text}" }
            }
            ui::LabelTag { name: t!("overview-pelias-tool"), value: pelias.to_string() }
        }
    }
}
