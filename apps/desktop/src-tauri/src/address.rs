//! The web address a browser window shows, for `private` to judge.
//!
//! Read through Windows' accessibility tree from two places: the page itself
//! (its document's value is its address in Chromium browsers and Firefox) and
//! the address bar. Only the browser's own controls are walked, never the
//! page's, so it stays quick on a long page. Nothing here is kept or logged.

/// What a browser window says about where it is.
#[derive(Debug, Clone, Default)]
pub struct Page {
    /// The addresses of the pages in view, and the address bar's text. Empty
    /// when none could be read.
    pub shown: Vec<String>,
    /// The address bar's text while the cursor is in it: maybe half typed.
    pub typing: Option<String>,
    /// The window's own name, which can say more than its title does:
    /// Chrome adds "(Incognito)" only here.
    pub name: Option<String>,
    /// Its toolbar has a private window's badge.
    pub private: bool,
}

/// Read a browser window's address. Blocks for a moment, longer only while
/// nothing can be read yet.
pub fn read(id: i64) -> Page {
    imp::read(id)
}

#[cfg(not(windows))]
mod imp {
    pub fn read(_: i64) -> super::Page {
        super::Page::default()
    }
}

#[cfg(windows)]
mod imp {
    use super::Page;
    use crate::private::is_badge;
    use std::collections::VecDeque;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::UI::Accessibility::*;
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;

    /// A browser starts naming its controls when first asked, which can take
    /// a moment: how long to keep asking.
    const WAIT: Duration = Duration::from_millis(700);
    const POLL: Duration = Duration::from_millis(80);
    /// Limits for one walk. The controls around a page are about a hundred.
    const BUDGET: Duration = Duration::from_millis(500);
    const MAX_ELEMENTS: usize = 600;

    pub fn read(id: i64) -> Page {
        let since = Instant::now();
        loop {
            let page = walk(id).unwrap_or_default();
            if !page.shown.is_empty() || since.elapsed() > WAIT {
                return page;
            }
            std::thread::sleep(POLL);
        }
    }

    #[allow(non_upper_case_globals)]
    fn walk(id: i64) -> windows::core::Result<Page> {
        let h = HWND(id as isize as *mut _);
        let mut page = Page::default();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let ua: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let walker = ua.ControlViewWalker()?;
            let cache = ua.CreateCacheRequest()?;
            for p in [
                UIA_NamePropertyId,
                UIA_ControlTypePropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_ValueValuePropertyId,
            ] {
                cache.AddProperty(p)?;
            }
            cache.AddPattern(UIA_ValuePatternId)?;
            let root = ua.ElementFromHandleBuildCache(h, &cache)?;
            page.name = root.CachedName().ok().map(|n| n.to_string());
            // Everything in a minimised window counts as out of view.
            let away = IsIconic(h).as_bool();
            let started = Instant::now();
            let mut seen = 0;
            // The first text field in a toolbar is the address bar; without
            // one, the first text field outside the page.
            let mut bar: Option<(String, bool)> = None;
            let mut other: Option<(String, bool)> = None;
            // Level by level: the address bar and the page sit near the top.
            let mut queue: VecDeque<(IUIAutomationElement, bool)> = VecDeque::from([(root, false)]);
            'all: while let Some((parent, in_bar)) = queue.pop_front() {
                let mut next = walker.GetFirstChildElementBuildCache(&parent, &cache).ok();
                while let Some(el) = next {
                    seen += 1;
                    if seen > MAX_ELEMENTS || started.elapsed() > BUDGET {
                        break 'all;
                    }
                    next = walker.GetNextSiblingElementBuildCache(&el, &cache).ok();
                    let value = || {
                        el.GetCachedPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                            .and_then(|p| p.CachedValue())
                            .map(|v| v.to_string())
                            .unwrap_or_default()
                    };
                    match el.CachedControlType().unwrap_or_default() {
                        UIA_DocumentControlTypeId => {
                            let off = el.CachedIsOffscreen().is_ok_and(|b| b.as_bool());
                            let v = value();
                            if (!off || away) && !v.trim().is_empty() {
                                page.shown.push(v);
                            }
                        }
                        UIA_EditControlTypeId => {
                            let place = if in_bar { &mut bar } else { &mut other };
                            if place.is_none() {
                                let focused =
                                    el.CachedHasKeyboardFocus().is_ok_and(|b| b.as_bool());
                                *place = Some((value(), focused));
                            }
                        }
                        UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => {
                            page.private |= el.CachedName().is_ok_and(|n| is_badge(&n.to_string()));
                        }
                        UIA_ToolBarControlTypeId => queue.push_back((el, true)),
                        // Not into tabs, menus, lists or anything else with
                        // many children and no address.
                        UIA_WindowControlTypeId
                        | UIA_PaneControlTypeId
                        | UIA_GroupControlTypeId
                        | UIA_ComboBoxControlTypeId
                        | UIA_CustomControlTypeId => queue.push_back((el, in_bar)),
                        _ => {}
                    }
                }
            }
            match bar.or(other) {
                Some((text, true)) => page.typing = Some(text),
                Some((text, false)) if !text.trim().is_empty() => page.shown.push(text),
                _ => {}
            }
        }
        Ok(page)
    }
}
