use dioxus::prelude::*;
use dioxus_i18n::t;

use super::map::Map;
use super::{FeatureTable, JsonBlock, PageHeader, enc};
use crate::{api, ui};

/// A request to `/v1/place` or `/v1/reverse` and its result: the role of the Pelias demo pages.
#[component]
pub fn Search() -> Element {
    let mut reverse = use_signal(|| true);
    let ids = use_signal(|| "whosonfirst:locality:101748101".to_string());
    let mut lat = use_signal(|| "50.8466".to_string());
    let mut lon = use_signal(|| "4.3528".to_string());
    let size = use_signal(|| "10".to_string());
    let layers = use_signal(String::new);
    let mut result = use_signal(|| None::<Result<api::Response, String>>);
    let mut busy = use_signal(|| false);

    let send = move || {
        let path = if reverse() {
            let mut p = format!(
                "/v1/reverse?point.lat={}&point.lon={}&size={}",
                enc(&lat()),
                enc(&lon()),
                enc(&size())
            );
            if !layers().trim().is_empty() {
                p += &format!("&layers={}", enc(layers().trim()));
            }
            p
        } else {
            format!("/v1/place?ids={}", enc(ids().trim()))
        };
        spawn(async move {
            busy.set(true);
            result.set(Some(api::get(&api::origin(), &path).await));
            busy.set(false);
        });
    };

    rsx! {
        PageHeader { title: t!("search-title") }
        div { class: "mb-4 {ui::TAB_BAR}", role: "tablist",
            button {
                class: if reverse() { ui::TAB_ACTIVE } else { ui::TAB },
                role: "tab",
                aria_selected: reverse(),
                onclick: move |_| reverse.set(true),
                {t!("search-reverse")}
            }
            button {
                class: if reverse() { ui::TAB } else { ui::TAB_ACTIVE },
                role: "tab",
                aria_selected: !reverse(),
                onclick: move |_| reverse.set(false),
                {t!("search-place")}
            }
        }
        div { class: "mb-6 p-4 {ui::PANEL}",
            if reverse() {
                div { class: "grid gap-4 sm:grid-cols-4",
                    Field { label: t!("search-lat"), value: lat }
                    Field { label: t!("search-lon"), value: lon }
                    Field { label: t!("search-size"), value: size }
                    Field { label: t!("search-layers"), value: layers }
                }
                p { class: ui::FIELD_HELP, {t!("search-layers-help")} }
            } else {
                Field { label: t!("search-ids"), value: ids }
            }
            div { class: "mt-4",
                button { class: ui::BTN_PRIMARY, disabled: busy(), onclick: move |_| send(), {t!("search-send")} }
            }
        }
        Map {
            body: result().and_then(|r| r.ok()).map(|r| r.body),
            point: if reverse() { lat().parse().ok().zip(lon().parse().ok()) } else { None },
            center: (50.8466, 4.3528),
            on_pick: move |(a, o): (f64, f64)| {
                lat.set(format!("{a:.6}"));
                lon.set(format!("{o:.6}"));
                reverse.set(true);
                send();
            },
        }
        match result() {
            None => rsx! {},
            Some(Err(e)) => rsx! {
                ui::StateMark { state: ui::State::Alarm, label: t!("compare-error", error: e) }
            },
            Some(Ok(r)) => rsx! {
                p { class: "mb-3 text-sm text-slate",
                    {t!("search-results", count: r.body["features"].as_array().map_or(0, |a| a.len()), ms: format!("{:.0}", r.ms))}
                }
                FeatureTable { body: r.body.clone() }
                JsonBlock { body: r.body }
            },
        }
    }
}

#[component]
pub fn Field(label: String, value: Signal<String>) -> Element {
    let mut value = value;
    rsx! {
        label { class: "block",
            span { class: ui::FIELD_LABEL, "{label}" }
            input {
                class: ui::INPUT,
                value: "{value}",
                oninput: move |e| value.set(e.value()),
            }
        }
    }
}
