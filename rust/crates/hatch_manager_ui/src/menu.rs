//! The right-click menu, as Windows draws it. The kit says what is in it, and hears what was
//! chosen.

use spatial_hatch_kit::ui::{MenuAction, MenuItem, MenuRequest};

const MF_GRAYED: u32 = 0x1;
const MF_POPUP: u32 = 0x10;
const MF_SEPARATOR: u32 = 0x800;
const TPM_RIGHTBUTTON: u32 = 0x2;
const TPM_NONOTIFY: u32 = 0x80;
const TPM_RETURNCMD: u32 = 0x100;
const ERROR_POPUP_ALREADY_ACTIVE: i32 = 1446;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetLastError(code: u32);
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn ClientToScreen(window: isize, point: *mut Point) -> i32;
    fn TrackPopupMenuEx(
        menu: isize,
        flags: u32,
        x: i32,
        y: i32,
        window: isize,
        params: *const core::ffi::c_void,
    ) -> i32;
}

/// Shows the menu and waits for the choice, as every Windows menu does. `None` when nothing was
/// chosen. Call it on the window's own thread, between two frames.
pub fn show(
    window: isize,
    pixels_per_point: f32,
    request: &MenuRequest,
) -> Result<Option<MenuAction>, String> {
    let menu = Menu::new()?;
    let mut actions = Vec::new();
    menu.fill(&request.items, &mut actions)?;
    let mut at = Point {
        x: (request.position.x * pixels_per_point).round() as i32,
        y: (request.position.y * pixels_per_point).round() as i32,
    };
    // SAFETY: `window` is this thread's own window, `at` outlives the call, and `menu` lives
    // until the end of this function.
    let id = unsafe {
        if ClientToScreen(window, &mut at) == 0 {
            return Err(failure("placed"));
        }
        SetLastError(0);
        TrackPopupMenuEx(
            menu.0,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            window,
            std::ptr::null(),
        )
    };
    // Zero is no choice, or a menu that never opened. Other errors may be left from what the
    // window did while the menu was open, so only this one counts.
    if id == 0 && std::io::Error::last_os_error().raw_os_error() == Some(ERROR_POPUP_ALREADY_ACTIVE)
    {
        return Err(failure("shown"));
    }
    Ok(chosen(&actions, id))
}

/// The action with this number. Zero is no choice, so the first action is number one.
fn chosen(actions: &[MenuAction], id: i32) -> Option<MenuAction> {
    let index = usize::try_from(id).ok()?.checked_sub(1)?;
    actions.get(index).copied()
}

fn failure(what: &str) -> String {
    let error = std::io::Error::last_os_error();
    format!("The menu could not be {what}. {error}")
}

/// A menu that is gone when this is. Windows takes the menus inside it along.
struct Menu(isize);

impl Drop for Menu {
    fn drop(&mut self) {
        // SAFETY: this is the only owner of the menu.
        unsafe { DestroyMenu(self.0) };
    }
}

impl Menu {
    fn new() -> Result<Self, String> {
        // SAFETY: it takes nothing, and answers zero when it fails.
        match unsafe { CreatePopupMenu() } {
            0 => Err(failure("made")),
            menu => Ok(Self(menu)),
        }
    }

    /// Adds the items, and their actions to `actions` in the order of their numbers.
    fn fill(&self, items: &[MenuItem], actions: &mut Vec<MenuAction>) -> Result<(), String> {
        for item in items {
            match item {
                MenuItem::Action {
                    action,
                    label,
                    enabled,
                } => {
                    actions.push(*action);
                    let flags = if *enabled { 0 } else { MF_GRAYED };
                    self.append(flags, actions.len(), &text(*action, label))?;
                }
                MenuItem::Submenu {
                    label,
                    enabled,
                    items,
                } => {
                    let inside = Menu::new()?;
                    inside.fill(items, actions)?;
                    let flags = MF_POPUP | if *enabled { 0 } else { MF_GRAYED };
                    self.append(flags, inside.0 as usize, &plain(label))?;
                    // It belongs to this menu now.
                    std::mem::forget(inside);
                }
                MenuItem::Separator => self.append(MF_SEPARATOR, 0, "")?,
                // One from a newer kit that this window cannot show.
                _ => {}
            }
        }
        Ok(())
    }

    fn append(&self, flags: u32, id: usize, label: &str) -> Result<(), String> {
        let wide: Vec<u16> = label.encode_utf16().chain([0]).collect();
        // SAFETY: `wide` ends in a zero and outlives the call, which copies it.
        match unsafe { AppendMenuW(self.0, flags, id, wide.as_ptr()) } {
            0 => Err(failure("filled")),
            _ => Ok(()),
        }
    }
}

/// An action's text, with its key at the right as in any Windows menu.
fn text(action: MenuAction, label: &str) -> String {
    match action {
        MenuAction::Rename => format!("{}\tF2", plain(label)),
        _ => plain(label),
    }
}

/// Windows underlines the letter after a single `&`.
fn plain(label: &str) -> String {
    label.replace('&', "&&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetMenuItemCount(menu: isize) -> i32;
        fn GetMenuItemID(menu: isize, position: i32) -> u32;
        fn GetSubMenu(menu: isize, position: i32) -> isize;
        fn GetMenuState(menu: isize, item: u32, flags: u32) -> u32;
        fn GetMenuStringW(menu: isize, item: u32, text: *mut u16, max: i32, flags: u32) -> i32;
    }
    const MF_BYPOSITION: u32 = 0x400;

    fn label(menu: isize, position: u32) -> String {
        let mut text = [0u16; 64];
        // SAFETY: the menu is alive, and `text` is as long as it says.
        let length =
            unsafe { GetMenuStringW(menu, position, text.as_mut_ptr(), 64, MF_BYPOSITION) };
        String::from_utf16_lossy(&text[..length as usize])
    }

    #[test]
    fn a_menu_has_the_kits_items_and_a_choice_finds_its_action() {
        let items = [
            MenuItem::action(MenuAction::Rename, "Rename", true),
            MenuItem::action(MenuAction::Delete, "Delete", false),
            MenuItem::Separator,
            MenuItem::Submenu {
                label: "Export & more".into(),
                enabled: true,
                items: vec![MenuItem::action(MenuAction::Extra(7), ".pat", true)],
            },
            MenuItem::action(MenuAction::Extra(0), "New", true),
        ];
        let menu = Menu::new().unwrap();
        let mut actions = Vec::new();
        menu.fill(&items, &mut actions).unwrap();
        // SAFETY: the menu is alive to the end of the test.
        unsafe {
            assert_eq!(GetMenuItemCount(menu.0), 5);
            assert_eq!(GetMenuState(menu.0, 0, MF_BYPOSITION) & MF_GRAYED, 0);
            assert_eq!(GetMenuState(menu.0, 1, MF_BYPOSITION) & MF_GRAYED, 1);
            let inside = GetSubMenu(menu.0, 3);
            for (menu, position, action) in [
                (menu.0, 0, MenuAction::Rename),
                (menu.0, 1, MenuAction::Delete),
                (inside, 0, MenuAction::Extra(7)),
                (menu.0, 4, MenuAction::Extra(0)),
            ] {
                let id = GetMenuItemID(menu, position) as i32;
                assert_eq!(chosen(&actions, id), Some(action));
            }
        }
        assert_eq!(label(menu.0, 0), "Rename\tF2");
        assert_eq!(label(menu.0, 3), "Export && more");
        assert_eq!(chosen(&actions, 0), None);
        assert_eq!(chosen(&actions, 99), None);
    }
}
