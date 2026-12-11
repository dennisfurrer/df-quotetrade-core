// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Arrow key navigation. The arrows move focus to the nearest control in that direction, Enter and
//! Space press it, Escape clears it. While it is on, the root element has `data-keyboard` and the
//! focused control is outlined.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Element, FocusOptions, HtmlElement, HtmlInputElement, KeyboardEvent, MutationObserver, MutationObserverInit,
    ScrollIntoViewOptions, ScrollLogicalPosition,
};

/// Controls, and table rows that hold none, so the arrows can go through any table.
const TARGETS: &str = "a[href], button:not(:disabled), input:not(:disabled):not([type=hidden]), \
                       select:not(:disabled), textarea:not(:disabled), [role=button], tr.link, \
                       tbody tr:not(:has(a, button, input, select, textarea, [role=button]))";

/// Pages mark the element focus starts in: on its current control if it has one, else its first.
const START: &str = "[data-nav-start]";

const ON: &str = "data-keyboard";

/// Parts of the shell, in page order. Left and right wrap through the rows of one part before
/// moving on to the next.
const REGIONS: &str = ".banner, .top, .rail, .main, .status";

#[derive(Clone, Copy)]
enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn of(element: &Element) -> Self {
        let rect = element.get_bounding_client_rect();
        Self {
            left: rect.left().round() as i32,
            top: rect.top().round() as i32,
            right: rect.right().round() as i32,
            bottom: rect.bottom().round() as i32,
        }
    }

    fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    fn middle(&self) -> i32 {
        (self.top + self.bottom) / 2
    }
}

/// Position of the focused control and the path of its page.
type Last = Rc<RefCell<Option<(Rect, String)>>>;

pub fn install() {
    let last: Last = Rc::default();
    let keys = last.clone();
    window_event_listener(ev::keydown, move |event| on_key(&event, &keys));
    window_event_listener(ev::pointerdown, |_| set_on(false));
    watch(last);
}

fn on_key(event: &KeyboardEvent, last: &Last) {
    if event.default_prevented() || event.is_composing() || event.ctrl_key() || event.meta_key() || event.alt_key() {
        return;
    }
    let direction = match event.key().as_str() {
        "ArrowUp" => Direction::Up,
        "ArrowDown" => Direction::Down,
        "ArrowLeft" => Direction::Left,
        "ArrowRight" => Direction::Right,
        "Enter" | " " => return press(event),
        "Escape" => return clear(),
        _ => return,
    };
    if event.shift_key() {
        return;
    }
    let current = focused();
    if current.as_ref().is_some_and(|element| keeps_arrow(element, direction, event.repeat())) {
        return;
    }
    let next = match current {
        Some(element) => nearest(&element, direction).or_else(|| wrap(&element, direction)),
        None => start(),
    };
    if let Some(next) = next {
        event.prevent_default();
        set_on(true);
        focus(&next, true);
        remember(&next, last);
    }
}

/// Enter and Space press rows and book levels, and Space presses links.
fn press(event: &KeyboardEvent) {
    if !is_on() {
        return;
    }
    let Some(element) = focused() else { return };
    if element.tag_name() == "BUTTON"
        && let Ok(Some(tabs)) = element.closest(".tabbar")
    {
        return open_tab(event, &element, &tabs);
    }
    let pressed = match element.tag_name().as_str() {
        "BUTTON" | "SELECT" | "TEXTAREA" => false,
        "A" => event.key() == " ",
        "INPUT" => event.key() == "Enter" && input_type(&element) == "checkbox",
        _ => true,
    };
    if pressed && let Some(element) = element.dyn_ref::<HtmlElement>() {
        event.prevent_default();
        element.click();
    }
}

/// Presses a tab and moves focus to the first control or row in the pane it shows.
fn open_tab(event: &KeyboardEvent, tab: &Element, tabs: &Element) {
    let (Some(button), Some(card)) = (tab.dyn_ref::<HtmlElement>(), tabs.parent_element()) else { return };
    event.prevent_default();
    button.click();
    enter_pane(card, tab.clone(), 40);
}

/// Focuses the first control or row of the card's open pane, checking every 50 ms while it loads
/// and focus is still on the tab.
fn enter_pane(card: Element, tab: Element, tries: u32) {
    set_timeout(
        move || {
            if document().active_element().as_ref() != Some(&tab) {
                return;
            }
            let pane = card.query_selector(".pane:not([hidden])").ok().flatten();
            match pane.and_then(|pane| find(&pane, TARGETS).into_iter().next()) {
                Some(first) => focus(&first, true),
                None if tries > 1 => enter_pane(card, tab, tries - 1),
                None => {}
            }
        },
        Duration::from_millis(50),
    );
}

fn clear() {
    if !is_on() {
        return;
    }
    set_on(false);
    if let Some(element) = document().active_element().and_then(|element| element.dyn_into::<HtmlElement>().ok()) {
        let _ = element.blur();
    }
}

/// Whether the focused control uses this arrow itself. Text fields keep left and right except at
/// either end of the text; selects and number fields keep up and down.
fn keeps_arrow(element: &Element, direction: Direction, repeat: bool) -> bool {
    let vertical = matches!(direction, Direction::Up | Direction::Down);
    match element.tag_name().as_str() {
        "TEXTAREA" => true,
        "SELECT" => vertical,
        "INPUT" => match input_type(element).as_str() {
            "checkbox" | "button" | "submit" | "reset" => false,
            "radio" | "range" => true,
            "number" => vertical,
            _ => !vertical && (repeat || !at_end(element, direction)),
        },
        _ => false,
    }
}

fn at_end(element: &Element, direction: Direction) -> bool {
    let Some(input) = element.dyn_ref::<HtmlInputElement>() else { return true };
    let (Ok(Some(from)), Ok(Some(to))) = (input.selection_start(), input.selection_end()) else { return true };
    let length = u32::try_from(input.value().encode_utf16().count()).unwrap_or(u32::MAX);
    match direction {
        Direction::Left => from == 0 && to == 0,
        _ => from == length && to == length,
    }
}

fn input_type(element: &Element) -> String {
    element.dyn_ref::<HtmlInputElement>().map(HtmlInputElement::type_).unwrap_or_default()
}

fn is_text_field(element: &Element) -> bool {
    match element.tag_name().as_str() {
        "TEXTAREA" => true,
        "INPUT" => {
            !matches!(input_type(element).as_str(), "checkbox" | "radio" | "range" | "button" | "submit" | "reset")
        }
        _ => false,
    }
}

/// The focused element, if the arrows can reach it.
fn focused() -> Option<Element> {
    let element = document().active_element()?;
    (element.matches(TARGETS).unwrap_or(false) && !Rect::of(&element).is_empty()).then_some(element)
}

/// Visible elements under `root` that match `selector`, in document order.
fn find(root: &Element, selector: &str) -> Vec<Element> {
    let Ok(found) = root.query_selector_all(selector) else { return Vec::new() };
    (0..found.length())
        .filter_map(|index| found.item(index)?.dyn_into::<Element>().ok())
        .filter(|element| !Rect::of(element).is_empty())
        .collect()
}

/// The closest control in `direction`. Distance ahead counts once and distance to the side twice.
/// Ties go to the control nearest the left edge of `from` when moving up or down, and nearest its
/// middle when moving left or right. Left and right only reach another region in the same row.
fn nearest(element: &Element, direction: Direction) -> Option<Element> {
    let root = document().document_element()?;
    let width = root.client_width();
    let from = Rect::of(element);
    let region = element.closest(REGIONS).ok().flatten();
    let sideways = matches!(direction, Direction::Left | Direction::Right);
    find(&root, TARGETS)
        .into_iter()
        .filter_map(|element| {
            let to = Rect::of(&element);
            let across = gap((from.left, from.right), (to.left, to.right));
            let along = gap((from.top, from.bottom), (to.top, to.bottom));
            let left = gap((from.left, from.left), (to.left, to.right));
            let middle = gap((from.middle(), from.middle()), (to.top, to.bottom));
            let (ahead, side, offset) = match direction {
                Direction::Down => (to.top - from.bottom, across, left),
                Direction::Up => (from.top - to.bottom, across, left),
                Direction::Right => (to.left - from.right, along, middle),
                Direction::Left => (from.left - to.right, along, middle),
            };
            let elsewhere = sideways && along > 0 && element.closest(REGIONS).ok().flatten() != region;
            let hidden = along > 0 && is_beside(&element, width);
            (ahead >= -2 && !elsewhere && !hidden).then(|| ((ahead.max(0) + side * 2, offset), element))
        })
        .min_by_key(|(score, _)| *score)
        .map(|(_, element)| element)
}

/// Whether less than half of the element is in view sideways, within the window and any row that
/// scrolls sideways, as chips past the end of their row are.
fn is_beside(element: &Element, width: i32) -> bool {
    let rect = Rect::of(element);
    let (mut left, mut right) = (rect.left.max(0), rect.right.min(width));
    let mut parent = element.parent_element();
    while let Some(clip) = parent {
        if clip.scroll_width() > clip.client_width() {
            let bounds = Rect::of(&clip);
            left = left.max(bounds.left);
            right = right.min(bounds.right);
        }
        parent = clip.parent_element();
    }
    (right - left) * 2 < rect.right - rect.left
}

/// Space between two ranges on one axis, 0 when they overlap.
fn gap(range: (i32, i32), other: (i32, i32)) -> i32 {
    (other.0 - range.1).max(range.0 - other.1).max(0)
}

/// Right from the last control in a row goes to the first control of the row below, and left from
/// the first goes to the last control of the row above. Past the last row of a region it goes to
/// the next region, and from the last region back to the first.
fn wrap(element: &Element, direction: Direction) -> Option<Element> {
    let forward = match direction {
        Direction::Right => true,
        Direction::Left => false,
        Direction::Up | Direction::Down => return None,
    };
    let root = document().document_element()?;
    let regions = find(&root, REGIONS);
    let here = element.closest(REGIONS).ok().flatten();
    let (regions, index) = match here.and_then(|here| regions.iter().position(|region| *region == here)) {
        Some(index) => (regions, index),
        None => (vec![root], 0),
    };
    let from = Rect::of(element);
    let width = document().document_element()?.client_width();
    let in_view = |region: &Element| -> Vec<Element> {
        find(region, TARGETS).into_iter().filter(|other| !is_beside(other, width)).collect()
    };
    let rest: Vec<Element> = in_view(&regions[index])
        .into_iter()
        .filter(|other| {
            let to = Rect::of(other);
            if forward { to.top >= from.bottom - 2 } else { to.bottom <= from.top + 2 }
        })
        .collect();
    if !rest.is_empty() {
        return row_end(rest, forward);
    }
    let count = regions.len();
    (1..=count)
        .map(|step| if forward { (index + step) % count } else { (index + count - step) % count })
        .find_map(|next| row_end(in_view(&regions[next]), forward))
}

/// The first control of the top row of `controls`, or the last control of the bottom row.
fn row_end(controls: Vec<Element>, first: bool) -> Option<Element> {
    let placed: Vec<_> = controls.into_iter().map(|control| (Rect::of(&control), control)).collect();
    if first {
        let top = placed.iter().map(|(rect, _)| *rect).min_by_key(|rect| rect.top)?;
        placed.into_iter().filter(|(rect, _)| rect.top < top.bottom).min_by_key(|(rect, _)| (rect.left, rect.top))
    } else {
        let bottom = placed.iter().map(|(rect, _)| *rect).max_by_key(|rect| rect.bottom)?;
        placed
            .into_iter()
            .filter(|(rect, _)| rect.bottom > bottom.top)
            .max_by_key(|(rect, _)| (rect.right, rect.bottom))
    }
    .map(|(_, control)| control)
}

/// The first control in the page's marked element. Without one, the first control on screen that
/// is not a text field, then the first control in the page.
fn start() -> Option<Element> {
    let document = document();
    let root = document.document_element()?;
    let marked = find(&root, &format!("{START} :is({TARGETS})"));
    if let Some(first) = marked.iter().find(|element| element.has_attribute("aria-current")).or(marked.first()) {
        return Some(first.clone());
    }
    let page = document.query_selector("main").ok().flatten().unwrap_or_else(|| root.clone());
    let all = find(&page, TARGETS);
    let height = root.client_height();
    let on_screen = all.iter().find(|element| {
        let rect = Rect::of(element);
        rect.bottom > 0 && rect.top < height && !is_text_field(element)
    });
    on_screen.or(all.first()).cloned()
}

fn focus(element: &Element, scroll: bool) {
    let Some(element) = element.dyn_ref::<HtmlElement>() else { return };
    let options = FocusOptions::new();
    options.set_prevent_scroll(true);
    let _ = element.focus_with_options(&options);
    if document().active_element().as_ref() != Some(element.as_ref()) {
        element.set_tab_index(-1);
        let _ = element.focus_with_options(&options);
    }
    if scroll {
        let options = ScrollIntoViewOptions::new();
        options.set_block(ScrollLogicalPosition::Nearest);
        options.set_inline(ScrollLogicalPosition::Nearest);
        element.scroll_into_view_with_scroll_into_view_options(&options);
    }
}

fn remember(element: &Element, last: &Last) {
    *last.borrow_mut() = Some((Rect::of(element), path()));
}

fn path() -> String {
    window().location().pathname().unwrap_or_default()
}

fn is_on() -> bool {
    document().document_element().is_some_and(|root| root.has_attribute(ON))
}

fn set_on(on: bool) {
    let Some(root) = document().document_element() else { return };
    let _ = if on { root.set_attribute(ON, "") } else { root.remove_attribute(ON) };
}

/// Live updates re-render rows and book levels, and focus leaves with the old element. After each
/// change to the page, focus moves to the control now in the same place, unless the path changed.
fn watch(last: Last) {
    let changed = Closure::<dyn Fn()>::new(move || {
        if !is_on() {
            return;
        }
        if let Some(element) = focused() {
            remember(&element, &last);
            return;
        }
        let Some((rect, page)) = last.borrow().clone() else { return };
        let Some(root) = document().document_element() else { return };
        if page != path() {
            return;
        }
        let same = find(&root, TARGETS).into_iter().find(|element| {
            let now = Rect::of(element);
            (now.left - rect.left).abs() <= 4 && (now.top - rect.top).abs() <= 4
        });
        match same {
            Some(element) => focus(&element, false),
            None => *last.borrow_mut() = None,
        }
    });
    let Ok(observer) = MutationObserver::new(changed.as_ref().unchecked_ref()) else { return };
    changed.forget();
    let options = MutationObserverInit::new();
    options.set_child_list(true);
    options.set_subtree(true);
    if let Some(body) = document().body() {
        let _ = observer.observe_with_options(&body, &options);
    }
}
