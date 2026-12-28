//! Menus that open beside a button.

use dioxus::prelude::*;
use wasm_bindgen::JsCast;

use crate::app::{Overlay, use_app};
use crate::controls::Icon;
use crate::panels::{ColourMenu, OffersMenu};
use crate::views::{
    AddMenu, DisplayMenu, HandlesMenu, LayoutMenu, SelectMenu, SnapMenu, TonesMenu, UnitsMenu, ViewMenu,
};

/// A menu beside the button that opened it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Popover {
    /// What is in it.
    pub menu: Menu,
    anchor: Anchor,
}

/// What a [`Popover`] shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// How the views share the page.
    Layout,
    /// What the view that was used last shows.
    Display,
    /// What can be selected and how a selection grows.
    Select,
    /// Where the handles are and which way they point.
    Handles,
    /// What can be added.
    Add,
    /// How far the steps of a movement go.
    Snap,
    /// The colours of the views.
    Tones,
    /// A length in every unit.
    Units,
    /// Everything about one view: where it looks from, and its place.
    View(usize),
    /// What can be put into this field of a tool.
    Offers(&'static str),
    /// The colours that this field of a tool can have.
    Colour(&'static str),
}

/// The sides of what a menu belongs to, in pixels of the page: left, top, right, bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Anchor([f64; 4]);

/// Below this width of the page a menu takes all of it.
const NARROW: f64 = 400.0;

impl Menu {
    /// The class of its style.
    const fn class(self) -> &'static str {
        match self {
            Self::Layout => "lay",
            Self::Display => "show",
            Self::Select => "select",
            Self::Handles => "place",
            Self::Add => "add",
            Self::Snap => "snap",
            Self::Tones => "tones",
            Self::Units => "units",
            Self::View(_) => "view",
            Self::Offers(_) => "offers",
            Self::Colour(_) => "paints",
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Layout => "Layout",
            Self::Display => "Display",
            Self::Select => "More ways to select",
            Self::Handles => "Place of the handles",
            Self::Add => "Add",
            Self::Snap => "Snap",
            Self::Tones => "Colours of the views",
            Self::Units => "Unit converter",
            Self::View(_) => "View",
            Self::Offers(_) => "Take from",
            Self::Colour(_) => "Colour",
        }
    }
}

impl Popover {
    /// Beside the button that was pressed.
    pub fn beside(menu: Menu, event: &MouseEvent) -> Option<Self> {
        let target = event.data().downcast::<web_sys::MouseEvent>()?.target()?;
        let sides = target.dyn_into::<web_sys::Element>().ok()?.closest("button").ok()??.get_bounding_client_rect();
        Some(Self { menu, anchor: Anchor([sides.left(), sides.top(), sides.right(), sides.bottom()]) })
    }

    /// Another menu in the same place.
    pub const fn then(self, menu: Menu) -> Self {
        Self { menu, ..self }
    }

    /// Beside the element that a selector finds.
    pub fn over(menu: Menu, selector: &str) -> Option<Self> {
        let sides = web_sys::window()?.document()?.query_selector(selector).ok()??.get_bounding_client_rect();
        Some(Self { menu, anchor: Anchor([sides.left(), sides.top(), sides.right(), sides.bottom()]) })
    }

    /// At a point of the views.
    pub fn over_views(menu: Menu, x: f64, y: f64) -> Option<Self> {
        let Anchor([left, top, ..]) = Self::over(menu, ".views")?.anchor;
        let (x, y) = (left + x, top + y);
        Some(Self { menu, anchor: Anchor([x, y, x, y]) })
    }

    /// On the side of the anchor where there is more room.
    fn style(&self) -> Option<String> {
        let window = web_sys::window()?;
        let (width, height) = (window.inner_width().ok()?.as_f64()?, window.inner_height().ok()?.as_f64()?);
        let Anchor([left, top, right, bottom]) = self.anchor;
        let across = if width < NARROW {
            String::from("left: 4px; right: 4px; width: auto")
        } else if right > width * 0.6 && left > width * 0.4 {
            format!("right: {}px; left: auto", (width - right).max(4.0))
        } else {
            format!("left: {}px; right: auto", left.max(4.0))
        };
        let along = if top > height * 0.6 {
            format!("bottom: {}px; top: auto; max-height: {}px", height - top + 10.0, top - 20.0)
        } else {
            format!("top: {}px; bottom: auto; max-height: {}px", bottom + 6.0, height - bottom - 16.0)
        };
        Some(format!("{across}; {along}"))
    }
}

/// A button that opens a menu, or closes it again.
#[component]
pub fn MenuButton(
    menu: Menu,
    #[props(default)] icon: String,
    #[props(default)] text: String,
    /// Whether the text goes away when there is little room.
    #[props(default)]
    optional: bool,
    #[props(default)] on: bool,
    /// A picture of what is chosen.
    children: Element,
) -> Element {
    let mut app = use_app();
    let is_open = app.overlay.read().is_some_and(|overlay| overlay.menu() == Some(menu));
    rsx! {
        button {
            class: if on || is_open { "on" },
            r#type: "button",
            title: menu.name(),
            aria_label: menu.name(),
            aria_haspopup: "dialog",
            aria_expanded: is_open,
            onclick: move |event| {
                let popover = Popover::beside(menu, &event).filter(|_| !is_open);
                app.overlay.set(popover.map(Overlay::Popover));
            },
            if !icon.is_empty() {
                Icon { name: icon }
            }
            {children}
            if !text.is_empty() {
                span { class: if optional { "optional" }, "{text}" }
            }
        }
    }
}

/// The menu that is open.
#[component]
pub fn OpenPopover(popover: Popover) -> Element {
    rsx! {
        div {
            // A new element, so that it is placed and focused again.
            key: "{popover:?}",
            class: "popover {popover.menu.class()}",
            style: popover.style().unwrap_or_default(),
            role: "dialog",
            aria_label: popover.menu.name(),
            tabindex: -1,
            onmounted: move |event| async move { drop(event.set_focus(true).await) },
            match popover.menu {
                Menu::Layout => rsx! { LayoutMenu {} },
                Menu::Display => rsx! { DisplayMenu {} },
                Menu::Select => rsx! { SelectMenu {} },
                Menu::Handles => rsx! { HandlesMenu {} },
                Menu::Add => rsx! { AddMenu {} },
                Menu::Snap => rsx! { SnapMenu {} },
                Menu::Tones => rsx! { TonesMenu {} },
                Menu::Units => rsx! { UnitsMenu {} },
                Menu::View(eye) => rsx! { ViewMenu { eye } },
                Menu::Offers(field) => rsx! { OffersMenu { field } },
                Menu::Colour(field) => rsx! { ColourMenu { field } },
            }
        }
    }
}
