mod askpass;
mod file;
mod files_sidebar;
mod info;
mod line_ruler;
mod markdown;
mod menu;
mod pty;
mod search;
mod search_panel;
mod settings;
mod settings_window;
mod sftp;
mod slide;
mod ssh;
mod ssh_card;
mod ssh_editor;
mod ssh_store;
mod ssh_window;
mod strings;
mod structured;
mod terminal;
mod terminal_pane;
mod window;

use self::file::{Mode, OpenFile};
use self::files_sidebar::FilesSidebar;
use self::markdown::Navigation;
use self::search_panel::SearchPanel;
use self::settings_window::SettingsWindow;
use self::ssh_window::SshWindow;
use self::strings::{error_text, strings};
use self::terminal_pane::TerminalPane;
use self::window::ReaderWindow;
use moru_reader::Encoding;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{define_class, msg_send, sel, ClassType, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication,
    NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply,
    NSControlTextEditingDelegate, NSModalResponseOK, NSOpenPanel, NSSplitView, NSSplitViewDelegate,
    NSTextFieldDelegate,
};
use objc2_app_kit::{
    NSBeep, NSControlStateValueOff, NSControlStateValueOn, NSDocumentController, NSDragOperation,
    NSDraggingInfo, NSMenuItem, NSMenuItemValidation, NSPasteboard, NSPasteboardNameFind,
    NSPasteboardTypeString, NSWindowDelegate, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSInteger, NSNotification, NSObject, NSObjectProtocol, NSString,
    NSTimer, NSURL,
};
use objc2_web_kit::{
    WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationType, WKWebView,
};
use std::cell::{OnceCell, RefCell};
use std::process::ExitCode;

#[derive(Default)]
struct State {
    window: OnceCell<ReaderWindow>,
    settings_window: OnceCell<SettingsWindow>,
    search_panel: OnceCell<Retained<SearchPanel>>,
    file: RefCell<Option<OpenFile>>,
    ssh_window: OnceCell<Retained<SshWindow>>,
    terminal: OnceCell<Retained<TerminalPane>>,
}

define_class!(
    // NSObject imposes no subclass invariants. AppKit calls this delegate on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSMenuItemValidation for Delegate {
        // Every menu item that targets the delegate is enabled; encoding items also show a check
        // on the one in use and need an open file.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> Bool {
            let action = item.action();
            let toggle = |name| {
                item.setState(if settings::view_flag(name) {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
                Bool::YES
            };
            if action == Some(sel!(toggleLineNumbers:)) {
                return toggle(settings::LINE_NUMBERS);
            }
            if action == Some(sel!(toggleWrap:)) {
                return toggle(settings::WRAP_LINES);
            }
            if action == Some(sel!(goToLine:)) {
                let current = self.ivars().file.borrow();
                return Bool::new(current.as_ref().is_some_and(|f| f.encoding.is_some()));
            }
            if action != Some(sel!(chooseEncoding:)) {
                return Bool::YES;
            }
            let current = self.ivars().file.borrow();
            let Some(file) = current.as_ref() else {
                item.setState(NSControlStateValueOff);
                return Bool::NO;
            };
            let chosen = file.chosen_encoding().map_or(0, encoding_tag);
            item.setState(if item.tag() == chosen {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            Bool::YES
        }
    }
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_launch(&self, _: &NSNotification) {
            self.ui().window.makeKeyAndOrderFront(None);
            #[allow(deprecated)] // Also activates unbundled cargo runs on macOS 11–13.
            NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
            let argument = std::env::args_os().nth(1)
                .filter(|path| !path.as_encoded_bytes().starts_with(b"-psn_"));
            if let Some(url) = argument.and_then(NSURL::from_file_path) {
                self.open(url);
            }
            // Repeats for the app's lifetime; this delegate implements checkFileOnDisk:.
            unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    1.0,
                    self,
                    sel!(checkFileOnDisk:),
                    None,
                    true,
                )
            };
        }

        #[unsafe(method(application:openFile:))]
        fn open_from_finder(&self, _: &NSApplication, filename: &NSString) -> bool {
            self.open(NSURL::fileURLWithPath_isDirectory(filename, false))
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn quit_after_close(&self, _: &NSApplication) -> bool { true }

        // 내장 터미널의 세션은 앱과 함께 끝나므로 먼저 묻습니다.
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _: &NSApplication) -> NSApplicationTerminateReply {
            if !self.ivars().terminal.get().is_some_and(|t| t.is_running()) {
                return NSApplicationTerminateReply::TerminateNow;
            }
            let s = strings();
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(s.terminal_quit_title));
            alert.setInformativeText(&NSString::from_str(s.terminal_quit_message));
            alert.addButtonWithTitle(&NSString::from_str(s.quit));
            alert.addButtonWithTitle(&NSString::from_str(s.cancel));
            if alert.runModal() == NSAlertFirstButtonReturn {
                NSApplicationTerminateReply::TerminateNow
            } else {
                // 창을 닫아서 온 경우에는 다시 보여 줍니다.
                self.ui().window.makeKeyAndOrderFront(None);
                NSApplicationTerminateReply::TerminateCancel
            }
        }

        // 유지하던 연결을 정리하고, 열어 보려고 내려받은 원격 파일을 남기지 않습니다.
        // 열려 있는 터미널 세션은 끊지 않습니다.
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            for host in ssh_store::load() {
                sftp::release(&host);
            }
            sftp::clear_cache();
        }
    }

    unsafe impl NSControlTextEditingDelegate for Delegate {
        // 설정의 셸 경로와 터미널 글꼴 입력란만 이 객체를 대리자로 씁니다.
        #[unsafe(method(controlTextDidChange:))]
        fn terminal_fields_changed(&self, _: &NSNotification) {
            if let Some(panel) = self.ivars().settings_window.get() {
                ssh_store::set_shell(&panel.shell.stringValue().to_string());
                ssh_store::set_font(&panel.terminal_font.stringValue().to_string());
            }
        }
    }

    unsafe impl NSTextFieldDelegate for Delegate {}

    unsafe impl NSSplitViewDelegate for Delegate {
        // 숨긴 사이드바의 구분선이 창 왼쪽 끝에 선으로 남지 않게 합니다.
        #[unsafe(method(splitView:shouldHideDividerAtIndex:))]
        fn hides_divider(&self, split: &NSSplitView, _: NSInteger) -> bool {
            split.arrangedSubviews().firstObject().is_some_and(|view| view.isHidden())
        }
    }

    unsafe impl NSWindowDelegate for Delegate {}

    // NSWindow hands dragging-destination messages to its delegate when no view takes them.
    impl Delegate {
        #[unsafe(method(draggingEntered:))]
        fn drag_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if dropped_file(info).is_some() {
                NSDragOperation::Copy
            } else {
                NSDragOperation::None
            }
        }

        #[unsafe(method(performDragOperation:))]
        fn drop_file(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            dropped_file(info).is_some_and(|url| self.open(url))
        }
    }

    unsafe impl WKNavigationDelegate for Delegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide_navigation(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            decision: &block2::DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // WebKit getters, called on the main thread inside its own delegate callback.
            let (clicked, url) = unsafe {
                (
                    action.navigationType() == WKNavigationType::LinkActivated,
                    action.request().URL(),
                )
            };
            let Some(url) = url else {
                decision.call((WKNavigationActionPolicy::Cancel,));
                return;
            };
            let target = url.absoluteString().unwrap_or_default().to_string();
            let (document, file) = self.ui().markdown_document();
            let policy = markdown::navigation(clicked, &target, &document, &file);
            let allow = policy == Navigation::Stay;
            decision.call((if allow {
                WKNavigationActionPolicy::Allow
            } else {
                WKNavigationActionPolicy::Cancel
            },));
            match policy {
                Navigation::OpenInBrowser => {
                    NSWorkspace::sharedWorkspace().openURL(&url);
                }
                Navigation::OpenInMoru => {
                    // Following a link from a rendered page keeps linked markdown rendered.
                    if self.open(url) {
                        if let Some(file) = self.ivars().file.borrow().as_ref() {
                            if file.rendered.is_some() {
                                self.ui().display(file, Mode::Preview);
                            }
                        }
                    }
                }
                Navigation::Stay | Navigation::Block => {}
            }
        }
    }

    impl Delegate {
        #[unsafe(method(openDocument:))]
        fn choose_file(&self, _: Option<&AnyObject>) {
            let panel = NSOpenPanel::openPanel(self.mtm());
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(false);
            panel.setAllowsMultipleSelection(false);
            if panel.runModal() == NSModalResponseOK {
                if let Some(url) = panel.URL() {
                    self.open(url);
                }
            }
        }

        #[unsafe(method(findFile:))]
        fn find_file(&self, _: Option<&AnyObject>) {
            self.ivars()
                .search_panel
                .get_or_init(|| SearchPanel::new(self))
                .show();
        }

        #[unsafe(method(showConnections:))]
        fn show_connections(&self, _: Option<&AnyObject>) {
            self.ivars()
                .ssh_window
                .get_or_init(|| {
                    let ui = self.ui();
                    let sidebar = FilesSidebar::new(
                        self.mtm(),
                        ui.window.clone(),
                        ui.sidebar.clone(),
                        ui.status_bar.clone(),
                        self.terminal().clone(),
                    );
                    SshWindow::new(self.mtm(), sidebar, self.terminal().clone())
                })
                .show();
        }

        #[unsafe(method(toggleTerminal:))]
        fn toggle_terminal(&self, _: Option<&AnyObject>) {
            if let Some(terminal) = self.ivars().terminal.get() {
                terminal.toggle();
            }
        }

        #[unsafe(method(toggleFileList:))]
        fn toggle_file_list(&self, _: Option<&AnyObject>) {
            // 접속 목록을 연 적이 없으면 파일 목록도 없습니다.
            if let Some(connections) = self.ivars().ssh_window.get() {
                connections.toggle_file_list();
            }
        }

        #[unsafe(method(changeTerminal:))]
        fn change_terminal(&self, _: Option<&AnyObject>) {
            if let Some(panel) = self.ivars().settings_window.get() {
                ssh_store::set_terminal(panel.terminal());
            }
        }

        #[unsafe(method(showSettings:))]
        fn show_settings(&self, _: Option<&AnyObject>) {
            self.ivars()
                .settings_window
                .get_or_init(|| SettingsWindow::new(self, self.ui().settings()))
                .show();
        }

        #[unsafe(method(changeSetting:))]
        fn change_setting(&self, _: Option<&AnyObject>) {
            let Some(panel) = self.ivars().settings_window.get() else { return };
            let ui = self.ui();
            let (old, new) = (ui.settings(), panel.read());
            settings::save(&new);
            settings::save_language(old.language, new.language);
            ui.set_settings(new);
            if new.theme != old.theme {
                settings::apply_theme(&NSApplication::sharedApplication(self.mtm()), new.theme);
            }
            if new.text_font_size != old.text_font_size {
                ui.set_text_font_size(new.text_font_size);
            }
            if new.allow_remote_images != old.allow_remote_images && ui.mode() == Mode::Preview {
                if let Some(file) = self.ivars().file.borrow().as_ref() {
                    ui.display(file, Mode::Preview);
                }
            }
            let next = settings::resolve_language(new.language, settings::system_language().as_deref());
            panel.set_restart_note_visible(next != strings::language());
        }

        #[unsafe(method(changeMode:))]
        fn change_mode(&self, _: Option<&AnyObject>) {
            if let Some(file) = self.ivars().file.borrow().as_ref() {
                self.ui().display(file, self.ui().mode());
            }
        }

        #[unsafe(method(previousPage:))]
        fn previous_page(&self, _: Option<&AnyObject>) {
            self.navigate(|file| file.page_number().checked_sub(1));
        }

        #[unsafe(method(nextPage:))]
        fn next_page(&self, _: Option<&AnyObject>) {
            self.navigate(|file| Some(file.page_number() + 1));
        }

        #[unsafe(method(showInfo:))]
        fn show_info(&self, _: Option<&AnyObject>) {
            let current = self.ivars().file.borrow();
            let Some(file) = current.as_ref() else { return };
            let (name, text, hash) = info::describe(file);
            drop(current);
            let s = strings();
            let alert = NSAlert::new(self.mtm());
            alert.setMessageText(&NSString::from_str(&name));
            alert.setInformativeText(&NSString::from_str(&text));
            alert.addButtonWithTitle(&NSString::from_str(s.ok));
            if hash.is_some() {
                alert.addButtonWithTitle(&NSString::from_str(s.copy_hash));
            }
            let response = alert.runModal();
            if let Some(hash) = hash.filter(|_| response == NSAlertSecondButtonReturn) {
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                board.setString_forType(&NSString::from_str(&hash), unsafe { NSPasteboardTypeString });
            }
        }

        #[unsafe(method(chooseEncoding:))]
        fn choose_encoding(&self, sender: &NSMenuItem) {
            let ui = self.ui();
            let mut current = self.ivars().file.borrow_mut();
            let Some(file) = current.as_mut() else { return };
            let tag = sender.tag();
            file.choose_encoding(ENCODINGS.get((tag as usize).wrapping_sub(1)).copied());
            // A deliberate choice is meant to be read, so leave the preview and hex for text.
            ui.display(file, Mode::Text);
        }

        #[unsafe(method(closeDocument:))]
        fn close_document_action(&self, _: Option<&AnyObject>) {
            self.close_document();
        }

        #[unsafe(method(toggleLineNumbers:))]
        fn toggle_line_numbers(&self, _: Option<&AnyObject>) {
            let on = !settings::view_flag(settings::LINE_NUMBERS);
            settings::set_view_flag(settings::LINE_NUMBERS, on);
            self.ui().set_line_numbers(on);
        }

        #[unsafe(method(toggleWrap:))]
        fn toggle_wrap(&self, _: Option<&AnyObject>) {
            let on = !settings::view_flag(settings::WRAP_LINES);
            settings::set_view_flag(settings::WRAP_LINES, on);
            self.ui().set_wrap(on);
        }

        #[unsafe(method(goToLine:))]
        fn go_to_line(&self, _: Option<&AnyObject>) {
            let first = match self.ivars().file.borrow().as_ref() {
                Some(file) if file.encoding.is_some() => file.first_line,
                _ => return,
            };
            let Some(line) = self.ask_line(first) else { return };
            let ui = self.ui();
            let mut current = self.ivars().file.borrow_mut();
            let Some(file) = current.as_mut() else { return };
            match file.go_to_line(line) {
                Ok(Some(at)) => {
                    self.hide_terminal();
                    ui.display(file, Mode::Text);
                    ui.select_line(file, at);
                }
                Ok(None) => NSBeep(),
                Err(error) => {
                    drop(current);
                    self.alert(strings().cannot_open_page, &error_text(&error));
                }
            }
        }

        #[unsafe(method(showFind:))]
        fn show_find(&self, _: Option<&AnyObject>) {
            if self.switch_off_preview() {
                self.ui().show_find_bar();
            }
        }

        #[unsafe(method(findNext:))]
        fn find_next(&self, _: Option<&AnyObject>) {
            self.find_step(true);
        }

        #[unsafe(method(findPrevious:))]
        fn find_previous(&self, _: Option<&AnyObject>) {
            self.find_step(false);
        }

        #[unsafe(method(checkFileOnDisk:))]
        fn check_file_on_disk(&self, _: Option<&AnyObject>) {
            self.reload_if_changed();
        }

        #[unsafe(method(goToPage:))]
        fn go_to_page(&self, _: Option<&AnyObject>) {
            self.navigate(|_| self.ui().page_input.stringValue().to_string().trim().parse().ok());
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State::default());
        // NSObject's designated initializer takes no arguments.
        unsafe { msg_send![super(this), init] }
    }

    fn ui(&self) -> &ReaderWindow {
        self.ivars().window.get_or_init(|| {
            let window = ReaderWindow::new(self);
            window.set_settings(settings::load());
            window
        })
    }

    fn terminal(&self) -> &Retained<TerminalPane> {
        self.ivars().terminal.get_or_init(|| {
            let ui = self.ui();
            let (slot, behind) = ui.terminal_parts();
            TerminalPane::new(self.mtm(), ui.window.clone(), slot, behind)
        })
    }

    fn open(&self, url: Retained<NSURL>) -> bool {
        let name = url.lastPathComponent().unwrap_or_default();
        match OpenFile::open(url) {
            Ok(file) => {
                let ui = self.ui();
                // 파일을 열면 터미널 대신 파일 보기를 보여 줍니다.
                if let Some(terminal) = self.ivars().terminal.get() {
                    terminal.hide();
                }
                ui.opened(&file, &name);
                if file
                    .url
                    .to_file_path()
                    .is_some_and(|p| file::belongs_in_recents(&p))
                {
                    NSDocumentController::sharedDocumentController(self.mtm())
                        .noteNewRecentDocumentURL(&file.url);
                }
                *self.ivars().file.borrow_mut() = Some(file);
                ui.window.makeKeyAndOrderFront(None);
                true
            }
            Err(err) => {
                self.alert(
                    &(strings().cannot_open)(&name.to_string()),
                    &error_text(&err),
                );
                false
            }
        }
    }

    /// Closes the open file and shows the empty window; with nothing open, closes the window.
    fn close_document(&self) {
        let Some(ui) = self.ivars().window.get() else {
            return;
        };
        if self.ivars().file.borrow_mut().take().is_none() {
            ui.window.performClose(None);
            return;
        }
        self.hide_terminal();
        ui.closed();
    }

    /// Find works on the file view, so the terminal makes way for it.
    fn hide_terminal(&self) {
        if let Some(terminal) = self.ivars().terminal.get().filter(|t| t.is_visible()) {
            terminal.hide();
        }
    }

    /// Leaves the terminal and the preview for text (or hex) so find has something visible to
    /// search. False with no file.
    fn switch_off_preview(&self) -> bool {
        let current = self.ivars().file.borrow();
        let Some(file) = current.as_ref() else {
            return false;
        };
        self.hide_terminal();
        let ui = self.ui();
        if ui.mode() == Mode::Preview {
            ui.display(file, Mode::Text);
        }
        true
    }

    /// Moves to the next or previous match of the find bar's text anywhere in the file.
    /// Asks for a 1-based line number; `None` when cancelled or not a number.
    fn ask_line(&self, first: u64) -> Option<u64> {
        let s = strings();
        let field =
            objc2_app_kit::NSTextField::textFieldWithString(&NSString::from_str(""), self.mtm());
        field.setFrameSize(objc2_foundation::NSSize::new(200.0, 24.0));
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(s.go_to_line.trim_end_matches('…')));
        alert.setInformativeText(&NSString::from_str(&(s.go_to_line_info)(first)));
        alert.addButtonWithTitle(&NSString::from_str(s.ok));
        alert.addButtonWithTitle(&NSString::from_str(s.cancel));
        alert.setAccessoryView(Some(&field));
        alert.window().setInitialFirstResponder(Some(&field));
        if alert.runModal() != NSAlertFirstButtonReturn {
            return None;
        }
        field
            .stringValue()
            .to_string()
            .trim()
            .parse()
            .ok()
            .filter(|&n| n > 0)
    }

    fn find_step(&self, forward: bool) {
        let query = unsafe {
            NSPasteboard::pasteboardWithName(NSPasteboardNameFind)
                .stringForType(NSPasteboardTypeString)
        }
        .map(|s| s.to_string())
        .unwrap_or_default();
        if query.is_empty() {
            if self.switch_off_preview() {
                self.ui().show_find_bar();
            }
            return;
        }
        let ui = self.ui();
        let mut current = self.ivars().file.borrow_mut();
        let Some(file) = current.as_mut() else { return };
        // The find bar ignores case by default, so ⌘G does too.
        match file.find(&query, forward, true) {
            Ok(Some(at)) => {
                self.hide_terminal();
                let mode = match ui.mode() {
                    Mode::Preview => Mode::Text,
                    mode => mode,
                };
                ui.display(file, mode);
                if ui.mode() == Mode::Text {
                    ui.select_match(file, at, &query);
                }
            }
            Ok(None) => NSBeep(),
            Err(err) => {
                drop(current);
                self.alert(strings().cannot_open_page, &error_text(&err));
            }
        }
    }

    /// Rereads the open file when it changed on disk, keeping the view and the page.
    fn reload_if_changed(&self) {
        let mut current = self.ivars().file.borrow_mut();
        let Some(old) = current.as_ref().filter(|file| file.changed_on_disk()) else {
            return;
        };
        // A file that can no longer be read keeps its last contents on screen.
        let Ok(mut file) = OpenFile::open(old.url.clone()) else {
            return;
        };
        file.choose_encoding(old.chosen_encoding());
        let page = old.page_number().min(file.page_count());
        if page > 1 && file.go_to(page).is_err() {
            return;
        }
        self.ui().reloaded(&file);
        *current = Some(file);
    }

    fn navigate(&self, number: impl FnOnce(&OpenFile) -> Option<u64>) {
        let ui = self.ui();
        let mut current = self.ivars().file.borrow_mut();
        let Some(file) = current.as_mut() else { return };
        let result = match number(file) {
            Some(n) if (1..=file.page_count()).contains(&n) => {
                file.go_to(n).map_err(|e| error_text(&e))
            }
            _ => Err((strings().page_range)(file.page_count())),
        };
        match result {
            Ok(()) => ui.display(file, ui.mode()),
            Err(message) => {
                ui.set_page_number(file.page_number());
                drop(current);
                self.alert(strings().cannot_open_page, &message);
            }
        }
    }

    fn alert(&self, title: &str, message: &str) {
        let alert = NSAlert::new(self.mtm());
        alert.setMessageText(&NSString::from_str(title));
        alert.setInformativeText(&NSString::from_str(message));
        alert.addButtonWithTitle(&NSString::from_str(strings().ok));
        alert.runModal();
    }
}

pub(super) fn run() -> ExitCode {
    // ssh가 비밀번호를 물으려고 부른 실행이면 창 없이 답하고 끝냅니다.
    // 잘린 경로는 UTF-8이 아닐 수 있습니다.
    if let (Ok(id), Some(prompt)) = (std::env::var(ssh::ASKPASS_ID), std::env::args_os().nth(1)) {
        return autoreleasepool(|_| askpass::run(&id, &prompt.to_string_lossy()));
    }
    let mtm = MainThreadMarker::new().expect("AppKit requires the main thread");
    autoreleasepool(|_| {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let stored = settings::load();
        strings::set_language(settings::resolve_language(
            stored.language,
            settings::current_localization().as_deref(),
        ));
        settings::apply_theme(&app, stored.theme);
        let delegate = Delegate::new(mtm);
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        menu::install(&app, &delegate);
        app.run();
    });
    ExitCode::SUCCESS
}

/// Encodings offered in View > Text Encoding, after "Automatic".
pub(super) const ENCODINGS: [Encoding; 4] = [
    Encoding::Utf8,
    Encoding::Utf16Le,
    Encoding::Utf16Be,
    Encoding::Cp949,
];

fn encoding_tag(encoding: Encoding) -> isize {
    ENCODINGS
        .iter()
        .position(|&e| e == encoding)
        .map_or(0, |i| i as isize + 1)
}

/// The first non-folder file URL on a drag's pasteboard.
fn dropped_file(info: &ProtocolObject<dyn NSDraggingInfo>) -> Option<Retained<NSURL>> {
    // NSURL is a pasteboard-readable class; no reading options are needed for file URLs.
    let items = unsafe {
        info.draggingPasteboard()
            .readObjectsForClasses_options(&NSArray::from_slice(&[NSURL::class()]), None)
    }?;
    let urls: Vec<Retained<NSURL>> = items
        .iter()
        .filter_map(|item| item.downcast::<NSURL>().ok())
        .filter(|url| url.isFileURL())
        .collect();
    // Asks the disk, so a symlinked folder without a trailing slash still counts as a folder.
    let folders: Vec<bool> = urls
        .iter()
        .map(|url| url.to_file_path().is_none_or(|path| path.is_dir()))
        .collect();
    file::first_openable(&folders).map(|i| urls[i].clone())
}
