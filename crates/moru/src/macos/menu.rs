use super::strings::{strings, Strings};
use super::Delegate;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{sel, MainThreadOnly};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSBackingStoreType, NSBorderType, NSColor,
    NSDocumentController, NSEventModifierFlags, NSFont, NSMenu, NSMenuItem,
    NSMutableParagraphStyle, NSPanel, NSTextView, NSWindowStyleMask, NSWindowTabbingMode,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSArray, NSPoint, NSRange, NSRect, NSSize, NSString, NSURL,
};
use std::path::Path;

fn recent_titles(paths: &[&str]) -> Vec<String> {
    let names = paths
        .iter()
        .map(|path| {
            Path::new(path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(path)
        })
        .collect::<Vec<_>>();
    names
        .iter()
        .zip(paths)
        .map(|(name, path)| {
            if names.iter().filter(|candidate| *candidate == name).count() > 1 {
                if let Some(folder) = Path::new(path).parent() {
                    return format!("{name} — {}", folder.display());
                }
            }
            (*name).to_owned()
        })
        .collect()
}

pub(super) fn recent_menu(delegate: &Delegate) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(
        NSMenu::alloc(delegate.mtm()),
        &NSString::from_str(strings().open_recent),
    );
    menu.setDelegate(Some(ProtocolObject::from_ref(delegate)));
    menu
}

pub(super) fn update_recents(menu: &NSMenu, delegate: &Delegate) {
    let mtm = delegate.mtm();
    let controller = NSDocumentController::sharedDocumentController(mtm);
    let files: Vec<_> = controller
        .recentDocumentURLs()
        .iter()
        .filter_map(|url| Some((url.path()?.to_string(), url)))
        .collect();
    let paths: Vec<_> = files.iter().map(|(path, _)| path.as_str()).collect();
    menu.removeAllItems();
    if files.is_empty() {
        let empty = NSMenuItem::new(mtm);
        empty.setTitle(&NSString::from_str(strings().no_recents));
        empty.setEnabled(false);
        menu.addItem(&empty);
        return;
    }
    unsafe {
        for ((path, url), title) in files.iter().zip(recent_titles(&paths)) {
            let item = menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(&title),
                Some(sel!(openRecentFile:)),
                ns_string!(""),
            );
            item.setToolTip(Some(&NSString::from_str(path)));
            item.setRepresentedObject(Some(url));
            item.setTarget(Some(delegate));
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(strings().clear_menu),
            Some(sel!(clearRecentDocuments:)),
            ns_string!(""),
        )
        .setTarget(Some(&controller));
    }
}

pub(super) fn install(app: &NSApplication, delegate: &Delegate) {
    let mtm = delegate.mtm();
    let bar = NSMenu::new(mtm);
    let submenu = |title: &NSString| -> Retained<NSMenu> {
        let item = NSMenuItem::new(mtm);
        item.setTitle(title);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), title);
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
        menu
    };

    let application = submenu(ns_string!("Moru"));
    let s = strings();
    let file = submenu(&NSString::from_str(s.file_menu));
    let edit = submenu(&NSString::from_str(s.edit_menu));
    let view = submenu(&NSString::from_str(s.view_menu));
    // AppKit fills this with the window list and the tab commands (next tab, merge windows).
    let windows = submenu(&NSString::from_str(s.window_menu));
    let help = submenu(&NSString::from_str(s.help_menu));
    // Each selector is a single-sender AppKit action. Standard commands use the responder chain.
    unsafe {
        application.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.about),
            Some(sel!(orderFrontStandardAboutPanel:)),
            ns_string!(""),
        );
        application.addItem(&NSMenuItem::separatorItem(mtm));
        let settings = application.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.settings_menu),
            Some(sel!(showSettings:)),
            ns_string!(","),
        );
        settings.setTarget(Some(delegate));
        application.addItem(&NSMenuItem::separatorItem(mtm));
        application.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.hide),
            Some(sel!(hide:)),
            ns_string!("h"),
        );
        application
            .addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(s.hide_others),
                Some(sel!(hideOtherApplications:)),
                ns_string!("h"),
            )
            .setKeyEquivalentModifierMask(
                NSEventModifierFlags::Command | NSEventModifierFlags::Option,
            );
        application.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.show_all),
            Some(sel!(unhideAllApplications:)),
            ns_string!(""),
        );
        application.addItem(&NSMenuItem::separatorItem(mtm));
        application.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.quit),
            Some(sel!(terminate:)),
            ns_string!("q"),
        );
        let open = file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.open_file),
            Some(sel!(openDocument:)),
            ns_string!("o"),
        );
        open.setTarget(Some(delegate));
        file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.open_recent),
            None,
            ns_string!(""),
        )
        .setSubmenu(Some(&recent_menu(delegate)));
        let find = file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.find_file),
            Some(sel!(findFile:)),
            ns_string!("k"),
        );
        find.setTarget(Some(delegate));
        file.addItem(&NSMenuItem::separatorItem(mtm));
        file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.file_info),
            Some(sel!(showInfo:)),
            ns_string!("i"),
        )
        .setTarget(Some(delegate));
        for (title, action, key, flags) in finder_tools(s) {
            let item = file.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            );
            item.setKeyEquivalentModifierMask(flags);
            item.setTarget(Some(delegate));
        }
        file.addItem(&NSMenuItem::separatorItem(mtm));
        // 대문자 키는 Shift를 포함합니다(⇧⌘K).
        let ssh = file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.ssh_menu),
            Some(sel!(showConnections:)),
            ns_string!("K"),
        );
        ssh.setTarget(Some(delegate));
        let toggle = file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.terminal_toggle),
            Some(sel!(toggleTerminal:)),
            ns_string!("j"),
        );
        toggle.setTarget(Some(delegate));
        let files = file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.files_toggle),
            Some(sel!(toggleFileList:)),
            ns_string!("["),
        );
        files.setTarget(Some(delegate));
        file.addItem(&NSMenuItem::separatorItem(mtm));
        file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.new_tab),
            Some(sel!(newTab:)),
            ns_string!("t"),
        )
        .setTarget(Some(delegate));
        // ⌘W closes the document first; the window closes (and the app quits) once it is empty.
        file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.close_document),
            Some(sel!(closeDocument:)),
            ns_string!("w"),
        )
        .setTarget(Some(delegate));
        file.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.close_window),
            Some(sel!(performClose:)),
            ns_string!("W"),
        );
        edit.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.undo),
            Some(sel!(undo:)),
            ns_string!("z"),
        );
        edit.addItem(&NSMenuItem::separatorItem(mtm));
        edit.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.cut),
            Some(sel!(cut:)),
            ns_string!("x"),
        );
        edit.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.copy),
            Some(sel!(copy:)),
            ns_string!("c"),
        );
        edit.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.paste),
            Some(sel!(paste:)),
            ns_string!("v"),
        );
        edit.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.select_all),
            Some(sel!(selectAll:)),
            ns_string!("a"),
        );
        edit.addItem(&NSMenuItem::separatorItem(mtm));
        // Find runs on the open file, so the delegate takes these, not the responder chain.
        for (title, action, key) in [
            (s.find, sel!(showFind:), "f"),
            (s.find_next, sel!(findNext:), "g"),
            (s.find_previous, sel!(findPrevious:), "G"),
        ] {
            edit.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
            .setTarget(Some(delegate));
        }
    }
    for mode in super::Mode::ALL {
        unsafe {
            let item = view.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(mode.title()),
                Some(sel!(changeMode:)),
                &NSString::from_str(mode.key()),
            );
            item.setTag(mode as isize);
            item.setTarget(Some(delegate));
        }
    }
    view.addItem(&NSMenuItem::separatorItem(mtm));
    // Tag 0 is automatic; the rest index ENCODINGS from 1. The delegate checks the current one.
    let encodings = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(s.text_encoding));
    let names = std::iter::once(s.encoding_auto).chain(super::ENCODINGS.iter().map(|e| e.label()));
    for (tag, name) in names.enumerate() {
        let item = unsafe {
            encodings.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(name),
                Some(sel!(chooseEncoding:)),
                ns_string!(""),
            )
        };
        item.setTag(tag as isize);
        unsafe { item.setTarget(Some(delegate)) };
        if tag == 0 {
            encodings.addItem(&NSMenuItem::separatorItem(mtm));
        }
    }
    unsafe {
        view.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.text_encoding),
            None,
            ns_string!(""),
        )
    }
    .setSubmenu(Some(&encodings));
    view.addItem(&NSMenuItem::separatorItem(mtm));
    // The delegate shows a check on the two toggles and needs text for going to a line.
    for (title, action, key) in [
        (s.line_numbers, sel!(toggleLineNumbers:), ""),
        (s.wrap_lines, sel!(toggleWrap:), ""),
        (s.go_to_line, sel!(goToLine:), "l"),
    ] {
        unsafe {
            view.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
            .setTarget(Some(delegate))
        };
    }
    view.addItem(&NSMenuItem::separatorItem(mtm));
    let command = NSEventModifierFlags::Command;
    for (title, action, key, modifiers) in [
        (s.split_pane, sel!(splitPane:), "\\", command),
        (
            s.other_pane,
            sel!(focusOtherPane:),
            "\\",
            command | NSEventModifierFlags::Option,
        ),
        (s.close_pane, sel!(closePane:), "|", command),
    ] {
        unsafe {
            let item = view.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            );
            item.setKeyEquivalentModifierMask(modifiers);
            item.setTarget(Some(delegate));
        };
    }
    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&windows));
    // ⌘/ lists every shortcut read back from this menu bar, so the list never goes stale.
    unsafe {
        help.addItemWithTitle_action_keyEquivalent(
            &NSString::from_str(s.keyboard_shortcuts),
            Some(sel!(showShortcuts:)),
            ns_string!("/"),
        )
        .setTarget(Some(delegate))
    };
    app.setHelpMenu(Some(&help));
}

pub(super) struct ShortcutWindow {
    window: Retained<NSPanel>,
    text: Retained<NSTextView>,
}

impl ShortcutWindow {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let title = NSString::from_str(strings().keyboard_shortcuts);
        let window = unsafe {
            let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
                NSPanel::alloc(mtm),
                NSRect::new(NSPoint::ZERO, NSSize::new(424.0, 548.0)),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Resizable,
                NSBackingStoreType::Buffered,
                false,
            );
            panel.setReleasedWhenClosed(false);
            panel.setRestorable(false);
            panel
        };
        window.setTabbingMode(NSWindowTabbingMode::Disallowed);
        window.setContentMinSize(NSSize::new(350.0, 240.0));
        window.setTitle(&title);
        window.setBackgroundColor(Some(&super::window::paper()));
        window.setTitlebarAppearsTransparent(true);
        window.center();

        let scroll = NSTextView::scrollableTextView(mtm);
        scroll.setBorderType(NSBorderType::NoBorder);
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        let text = scroll
            .documentView()
            .and_then(|view| view.downcast::<NSTextView>().ok())
            .expect("NSTextView.scrollableTextView document");
        text.setAccessibilityLabel(Some(&title));
        text.setRichText(true);
        text.setEditable(false);
        text.setSelectable(true);
        text.setDrawsBackground(false);
        text.setTextContainerInset(NSSize::new(22.0, 18.0));
        let style = NSMutableParagraphStyle::new();
        style.setTabStops(Some(&NSArray::new()));
        style.setDefaultTabInterval(80.0);
        style.setHeadIndent(80.0);
        style.setLineSpacing(6.0);
        text.setDefaultParagraphStyle(Some(&style));
        window.setContentView(Some(&scroll));
        window.setInitialFirstResponder(Some(&text));
        Self { window, text }
    }

    pub fn show(&self) {
        let list = shortcut_list(&NSApplication::sharedApplication(self.window.mtm()));
        self.text.setString(&NSString::from_str(&list));
        self.text.setFont(Some(&NSFont::systemFontOfSize(14.0)));
        self.text.setTextColor(Some(&NSColor::labelColor()));
        let heading = NSFont::boldSystemFontOfSize(16.0);
        let shortcut = NSFont::systemFontOfSize_weight(14.0, 0.3);
        let accent = super::window::indigo();
        let mut start = 0;
        for line in list.lines() {
            let length = line.encode_utf16().count();
            if let Some((key, _)) = line.split_once('\t') {
                let range = NSRange::new(start, key.encode_utf16().count());
                self.text.setFont_range(&shortcut, range);
                self.text.setTextColor_range(Some(&accent), range);
            } else if !line.is_empty() {
                self.text
                    .setFont_range(&heading, NSRange::new(start, length));
            }
            start += length + 1;
        }
        self.text.setSelectedRange(NSRange::new(0, 0));
        self.text.scrollPoint(NSPoint::ZERO);
        self.window.makeKeyAndOrderFront(None);
    }
}

fn shortcut_list(app: &NSApplication) -> String {
    let mut out = String::new();
    let Some(bar) = app.mainMenu() else {
        return out;
    };
    for top in bar.itemArray() {
        let Some(menu) = top.submenu() else { continue };
        let mut lines = Vec::new();
        collect(&menu, &mut lines);
        if lines.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!("{}\n", menu.title()));
        for line in lines {
            out.push_str(&format!("{line}\n"));
        }
    }
    out
}

fn collect(menu: &NSMenu, lines: &mut Vec<String>) {
    for item in menu.itemArray() {
        if item.isHidden() {
            continue;
        }
        if let Some(sub) = item.submenu() {
            collect(&sub, lines);
            continue;
        }
        let key = item.keyEquivalent().to_string();
        let label = shortcut_label(&key, item.keyEquivalentModifierMask());
        if !label.is_empty() {
            lines.push(format!("{label}\t{}", item.title()));
        }
    }
}

/// "⇧⌘G" for the key "G" with Command: an upper-case letter means Shift, as AppKit reads it.
pub(super) fn shortcut_label(key: &str, flags: NSEventModifierFlags) -> String {
    if key.is_empty() {
        return String::new();
    }
    let (key, flags) = match key {
        "|" => ("\\", flags | NSEventModifierFlags::Shift),
        " " => ("␣", flags),
        "\t" => ("⇥", flags),
        "\u{19}" => ("⇥", flags | NSEventModifierFlags::Shift),
        "\r" => ("↩", flags),
        _ => (key, flags),
    };
    let shift = flags.contains(NSEventModifierFlags::Shift) || key.chars().any(char::is_uppercase);
    [
        (flags.contains(NSEventModifierFlags::Function), "fn "),
        (flags.contains(NSEventModifierFlags::Control), "⌃"),
        (flags.contains(NSEventModifierFlags::Option), "⌥"),
        (shift, "⇧"),
        (flags.contains(NSEventModifierFlags::Command), "⌘"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, mark)| *mark)
    .collect::<String>()
        + &key.to_uppercase()
}

/// File menu items that act on the open file: title, action, key and modifiers.
pub(super) fn finder_tools(
    s: &Strings,
) -> Vec<(&'static str, Sel, &'static str, NSEventModifierFlags)> {
    let command = NSEventModifierFlags::Command;
    vec![
        // An uppercase key includes Shift (⇧⌘R).
        (s.reveal_in_finder, sel!(revealInFinder:), "R", command),
        (
            s.copy_path,
            sel!(copyPath:),
            "c",
            command | NSEventModifierFlags::Option,
        ),
        (s.open_with, sel!(openWithApp:), "", command),
    ]
}

/// Whether a menu action needs a file open in the focused pane.
pub(super) fn needs_open_file(action: Sel) -> bool {
    [
        sel!(showInfo:),
        sel!(showFind:),
        sel!(findNext:),
        sel!(findPrevious:),
        sel!(revealInFinder:),
        sel!(copyPath:),
        sel!(openWithApp:),
    ]
    .contains(&action)
}

/// Whether `url` is an application bundle that files can be opened with.
pub(super) fn is_app_bundle(url: &NSURL) -> bool {
    url.pathExtension()
        .is_some_and(|ext| ext.to_string().eq_ignore_ascii_case("app"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_recents_show_their_location_without_expanding_every_file_name() {
        let paths = ["/x/log.txt", "/y/log.txt", "/z/notes.md"];
        assert_eq!(
            recent_titles(&paths),
            ["log.txt — /x", "log.txt — /y", "notes.md"]
        );
    }

    #[test]
    fn mode_keys_and_segment_order_match() {
        use super::super::Mode;
        for (mode, index, key) in [
            (Mode::Preview, 0, "1"),
            (Mode::Text, 1, "2"),
            (Mode::Hex, 2, "3"),
        ] {
            assert_eq!(mode.key(), key);
            assert_eq!(Mode::ALL[index] as usize, index);
            assert_eq!(mode as usize, index);
        }
    }

    #[test]
    fn file_menu_offers_finder_tools_with_their_shortcuts() {
        use super::super::strings::KOREAN;
        let shown: Vec<_> = finder_tools(&KOREAN)
            .iter()
            .map(|(title, action, key, flags)| (*title, *action, shortcut_label(key, *flags)))
            .collect();
        assert_eq!(
            shown,
            [
                ("Finder에서 보기", sel!(revealInFinder:), "⇧⌘R".to_owned()),
                ("경로 복사", sel!(copyPath:), "⌥⌘C".to_owned()),
                ("다른 앱으로 열기…", sel!(openWithApp:), String::new()),
            ]
        );
    }

    #[test]
    fn finder_tools_need_an_open_file() {
        for action in [sel!(revealInFinder:), sel!(copyPath:), sel!(openWithApp:)] {
            assert!(needs_open_file(action), "{action:?}");
        }
        assert!(!needs_open_file(sel!(openDocument:)));
        assert!(needs_open_file(sel!(showInfo:)));
        assert!(needs_open_file(sel!(showFind:)));
        assert!(!needs_open_file(sel!(findFile:)));
    }

    #[test]
    fn opens_files_only_with_app_bundles() {
        let url = |path: &str| NSURL::fileURLWithPath(&NSString::from_str(path));
        assert!(is_app_bundle(&url("/Applications/TextEdit.app")));
        assert!(is_app_bundle(&url("/Applications/Old.APP")));
        assert!(!is_app_bundle(&url("/Applications/notes.txt")));
        assert!(!is_app_bundle(&url("/Applications")));
    }

    #[test]
    fn system_shortcuts_keep_the_function_and_space_keys_visible() {
        let function = NSEventModifierFlags::Function;
        assert_eq!(shortcut_label("f", function), "fn F");
        assert_eq!(
            shortcut_label("c", function | NSEventModifierFlags::Control),
            "fn ⌃C"
        );
        assert_eq!(shortcut_label(" ", NSEventModifierFlags::Command), "⌘␣");
    }

    #[test]
    fn labels_shortcuts_like_the_menu_bar() {
        let command = NSEventModifierFlags::Command;
        assert_eq!(shortcut_label("o", command), "⌘O");
        assert_eq!(shortcut_label("G", command), "⇧⌘G");
        assert_eq!(shortcut_label("W", command), "⇧⌘W");
        assert_eq!(shortcut_label("\\", command), "⌘\\");
        assert_eq!(
            shortcut_label("\\", command | NSEventModifierFlags::Option),
            "⌥⌘\\"
        );
        assert_eq!(shortcut_label("|", command), "⇧⌘\\");
        assert_eq!(
            shortcut_label("\\", command | NSEventModifierFlags::Shift),
            "⇧⌘\\"
        );
        assert_eq!(
            shortcut_label("f", command | NSEventModifierFlags::Control),
            "⌃⌘F"
        );
        assert_eq!(shortcut_label("\t", NSEventModifierFlags::Control), "⌃⇥");
        assert_eq!(
            shortcut_label("\u{19}", NSEventModifierFlags::Control),
            "⌃⇧⇥"
        );
        assert_eq!(shortcut_label("\r", command), "⌘↩");
        assert_eq!(shortcut_label("", command), "");
    }
}
