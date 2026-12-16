use super::file::Mode;
use super::files_sidebar;
use super::pane::Pane;
use super::settings::{self, Settings};
use super::slide::{self, Slide};
use super::strings::strings;
use super::Delegate;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{sel, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAccessibility, NSAnimatablePropertyContainer, NSAnimationContext, NSAppearance,
    NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSBackingStoreType, NSBox,
    NSBoxType, NSButton, NSCellImagePosition, NSClickGestureRecognizer, NSColor, NSControlSize,
    NSFont, NSImage, NSImageScaling, NSImageSymbolConfiguration, NSImageView, NSLayoutAttribute,
    NSLayoutGuide, NSSegmentedControl, NSSplitView, NSSplitViewDividerStyle, NSStackView,
    NSTextField, NSTitlebarAccessoryViewController, NSTitlebarSeparatorStyle,
    NSUserInterfaceLayoutOrientation, NSView, NSVisualEffectMaterial, NSVisualEffectView, NSWindow,
    NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebpagePreferences};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

const TOOLBAR_HEIGHT: f64 = 44.0;
pub(super) const FOOTER_HEIGHT: f64 = 36.0;
const STATUS_HEIGHT: f64 = 24.0;

pub(super) struct ReaderWindow {
    pub window: Retained<NSWindow>,
    /// 원격 파일 목록이 들어갈 왼쪽 칸. 접속하기 전에는 숨깁니다.
    pub sidebar: Retained<Slide>,
    /// 창 아래의 연결 상태바. 접속하기 전에는 숨깁니다.
    pub status_bar: Retained<NSView>,
    /// 내장 터미널이 들어갈 칸. 파일 보기 위에 놓이며 접속하기 전에는 숨깁니다.
    terminal_slot: Retained<NSView>,
    toolbar: Rc<ReaderToolbar>,
    /// Holds one pane, or two side by side.
    panes_view: Retained<NSSplitView>,
    panes: RefCell<Vec<Rc<Pane>>>,
    settings: Rc<Cell<Settings>>,
    line_numbers: Rc<Cell<bool>>,
}

impl ReaderWindow {
    pub fn new(
        delegate: &Delegate,
        settings: Rc<Cell<Settings>>,
        line_numbers: Rc<Cell<bool>>,
    ) -> Self {
        let mtm = delegate.mtm();
        // The window is retained by this struct for its lifetime, including after close.
        let window = unsafe {
            let window = NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::ZERO, NSSize::new(920.0, 620.0)),
                NSWindowStyleMask::Titled
                    | NSWindowStyleMask::Closable
                    | NSWindowStyleMask::Miniaturizable
                    | NSWindowStyleMask::Resizable
                    | NSWindowStyleMask::FullSizeContentView,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window
        };
        window.setTitle(ns_string!("Moru"));
        window.setBackgroundColor(Some(&paper()));
        window.setTitlebarAppearsTransparent(true);
        window.setDelegate(Some(ProtocolObject::from_ref(delegate)));
        window.setTitlebarSeparatorStyle(NSTitlebarSeparatorStyle::None);
        window.setContentMinSize(NSSize::new(660.0, 320.0));
        window.setTabbingIdentifier(ns_string!("moru"));
        window.center();

        let (sidebar, root, status_bar) = split(delegate, &window);

        let toolbar = Rc::new(ReaderToolbar::new(delegate, &window));
        let top = window
            .contentLayoutGuide()
            .and_then(|guide| guide.downcast::<NSLayoutGuide>().ok())
            .expect("NSWindow content layout guide")
            .topAnchor();

        let panes_view = NSSplitView::new(mtm);
        panes_view.setVertical(true);
        panes_view.setDividerStyle(NSSplitViewDividerStyle::Thin);
        fill_below(&root, &panes_view, &top, 0.0);

        let terminal_slot = NSView::new(mtm);
        fill_below(&root, &terminal_slot, &top, 0.0);
        terminal_slot.setHidden(true);

        let this = Self {
            window,
            sidebar,
            status_bar,
            terminal_slot,
            toolbar,
            panes_view,
            panes: RefCell::default(),
            settings,
            line_numbers,
        };
        this.add_pane(delegate);
        this
    }

    /// Adds an empty pane on the right and gives it the focus.
    pub fn add_pane(&self, delegate: &Delegate) -> Rc<Pane> {
        let pane = Pane::new(
            delegate,
            &self.window,
            self.toolbar.clone(),
            &self.panes_view,
            self.settings.clone(),
            self.line_numbers.clone(),
        );
        pane.root
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(280.0)
            .setActive(true);
        // A click on an empty pane gives it the focus; the delegate implements focusPane:.
        let click = unsafe {
            NSClickGestureRecognizer::initWithTarget_action(
                NSClickGestureRecognizer::alloc(delegate.mtm()),
                Some(delegate),
                Some(sel!(focusPane:)),
            )
        };
        click.setDelaysPrimaryMouseButtonEvents(false);
        pane.root.addGestureRecognizer(&click);
        pane.set_wrap(settings::view_flag(settings::WRAP_LINES));
        self.panes.borrow_mut().push(pane.clone());
        if self.panes.borrow().len() > 1 {
            self.panes_view.layoutSubtreeIfNeeded();
            let half = self.panes_view.frame().size.width / 2.0;
            self.panes_view.setPosition_ofDividerAtIndex(half, 0);
        }
        self.focus(&pane);
        pane
    }

    /// Removes a pane when the window has another one, which takes the focus.
    pub fn remove_pane(&self, pane: &Rc<Pane>) {
        if self.panes.borrow().len() < 2 {
            return;
        }
        pane.closed();
        self.panes.borrow_mut().retain(|p| !Rc::ptr_eq(p, pane));
        pane.root.removeFromSuperview();
        let rest = self.panes.borrow()[0].clone();
        self.focus(&rest);
        rest.focus_content();
    }

    pub fn panes(&self) -> Vec<Rc<Pane>> {
        self.panes.borrow().clone()
    }

    pub fn is_split(&self) -> bool {
        self.panes.borrow().len() > 1
    }

    pub fn focused(&self) -> Rc<Pane> {
        let panes = self.panes.borrow();
        panes
            .iter()
            .find(|pane| pane.is_focused())
            .unwrap_or(&panes[0])
            .clone()
    }

    pub fn focus(&self, pane: &Rc<Pane>) {
        if pane.is_focused() {
            return;
        }
        let panes = self.panes();
        if self
            .window
            .firstResponder()
            .and_then(|r| r.downcast::<NSView>().ok())
            .and_then(|view| self.pane_holding(&view))
            .is_some_and(|old| !Rc::ptr_eq(&old, pane))
        {
            self.window.makeFirstResponder(None);
        }
        for other in panes.iter().filter(|p| !Rc::ptr_eq(p, pane)) {
            other.set_focused(false);
        }
        pane.set_focused(true);
    }

    /// The pane that holds `view`, such as a footer button or the first responder.
    pub fn pane_holding(&self, view: &NSView) -> Option<Rc<Pane>> {
        self.panes()
            .into_iter()
            .find(|pane| view.isDescendantOf(&pane.root))
    }

    /// 터미널을 넣을 칸과, 터미널을 보이는 동안 숨길 화면.
    pub fn terminal_parts(&self) -> (Retained<NSView>, [Retained<NSView>; 1]) {
        let panes: &NSView = &self.panes_view;
        (self.terminal_slot.clone(), [panes.retain()])
    }

    pub fn set_line_numbers(&self, on: bool) {
        self.line_numbers.set(on);
        for pane in self.panes() {
            pane.refresh_ruler();
        }
    }

    pub fn set_wrap(&self, wrap: bool) {
        for pane in self.panes() {
            pane.set_wrap(wrap);
        }
    }

    pub fn set_text_font_size(&self, size: f64) {
        for pane in self.panes() {
            pane.set_text_font_size(size);
        }
    }
}

/// 창을 왼쪽 사이드바, 오른쪽 파일 보기, 아래 상태바로 나눕니다.
/// 숨긴 사이드바와 상태바는 자리를 차지하지 않습니다.
fn split(
    delegate: &Delegate,
    window: &NSWindow,
) -> (Retained<Slide>, Retained<NSView>, Retained<NSView>) {
    let mtm = delegate.mtm();
    let split = NSSplitView::new(mtm);
    // 대리자는 창보다 오래 살며, 숨긴 사이드바의 구분선을 감춥니다.
    split.setDelegate(Some(ProtocolObject::from_ref(delegate)));
    split.setVertical(true);
    split.setDividerStyle(NSSplitViewDividerStyle::Thin);
    let effect = NSVisualEffectView::new(mtm);
    effect.setMaterial(NSVisualEffectMaterial::Sidebar);
    let sidebar = Retained::into_super(effect);
    let content = NSView::new(mtm);
    split.addArrangedSubview(&sidebar);
    split.addArrangedSubview(&content);
    // 창 크기를 바꾸면 파일 보기가 늘고 줄어듭니다.
    split.setHoldingPriority_forSubviewAtIndex(260.0, 0);
    let [minimum, _] = [&sidebar, &content].map(|view| {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        let minimum = view
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(240.0);
        minimum.setActive(true);
        minimum
    });
    let preferred = sidebar
        .widthAnchor()
        .constraintEqualToConstant(files_sidebar::WIDTH);
    // 구분선을 끌면 바뀔 수 있는 기본 너비입니다.
    preferred.setPriority(slide::RESTING_PRIORITY);
    preferred.setActive(true);
    sidebar.setHidden(true);

    let status_bar = NSView::new(mtm);
    status_bar.setHidden(true);
    let stack = NSStackView::stackViewWithViews(
        &NSArray::<NSView>::from_slice(&[&split, &status_bar]),
        mtm,
    );
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setSpacing(0.0);
    for view in [&split as &NSView, &status_bar] {
        view.widthAnchor()
            .constraintEqualToAnchor(&stack.widthAnchor())
            .setActive(true);
    }
    status_bar
        .heightAnchor()
        .constraintEqualToConstant(STATUS_HEIGHT)
        .setActive(true);
    window.setContentView(Some(&stack));
    let sidebar = Slide::new(mtm, sidebar, minimum, preferred);
    (sidebar, content, status_bar)
}

pub(super) fn markdown_view(delegate: &Delegate, frame: NSRect) -> Retained<WKWebView> {
    let mtm = delegate.mtm();
    // Plain WebKit objects created on the main thread; scripts in documents never run.
    unsafe {
        let page = WKWebpagePreferences::new(mtm);
        page.setAllowsContentJavaScript(false);
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setDefaultWebpagePreferences(Some(&page));
        let view = super::drop::web_view(delegate, frame, &configuration);
        // Public since macOS 12. On Big Sur the page's own stylesheet supplies the paper.
        if view.respondsToSelector(sel!(setUnderPageBackgroundColor:)) {
            view.setUnderPageBackgroundColor(Some(&paper()));
        }
        view
    }
}

pub(super) struct ReaderToolbar {
    accessory: Retained<NSTitlebarAccessoryViewController>,
    modes: Retained<NSSegmentedControl>,
    info: Retained<NSButton>,
    split: Retained<NSButton>,
}

impl ReaderToolbar {
    fn new(delegate: &Delegate, window: &NSWindow) -> Self {
        let mtm = delegate.mtm();
        let s = strings();
        let open = icon_button(delegate, "folder", s.open_file, "⌘O", sel!(openDocument:));
        let find = icon_button(
            delegate,
            "magnifyingglass",
            s.find_file,
            "⌘K",
            sel!(findFile:),
        );
        let info = icon_button(delegate, "info.circle", s.file_info, "⌘I", sel!(showInfo:));
        let split = icon_button(
            delegate,
            "rectangle.split.2x1",
            s.split_pane,
            "⌘\\",
            sel!(splitPane:),
        );
        let modes = NSSegmentedControl::new(mtm);
        modes.setSelectedSegmentBezelColor(Some(&segment_indigo()));
        modes.setAccessibilityLabel(Some(&NSString::from_str(s.view_mode)));
        modes.setSegmentCount(Mode::ALL.len() as isize);
        for (mode, symbol) in Mode::ALL
            .into_iter()
            .zip(["eye", "text.alignleft", "number"])
        {
            let i = mode as isize;
            modes.setLabel_forSegment(&NSString::from_str(mode.title()), i);
            modes.setImage_forSegment(system_image(symbol).as_deref(), i);
            let hint = format!("{}  (⌘{})", mode.title(), mode.key());
            modes.setToolTip_forSegment(Some(&NSString::from_str(&hint)), i);
        }
        unsafe {
            modes.setTarget(Some(delegate));
            modes.setAction(Some(sel!(changeMode:)));
        }
        let row = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(
                NSPoint::ZERO,
                NSSize::new(window.frame().size.width, TOOLBAR_HEIGHT),
            ),
        );
        let group = |buttons: &[&NSView]| {
            let stack = NSStackView::stackViewWithViews(&NSArray::from_slice(buttons), mtm);
            stack.setSpacing(4.0);
            stack
        };
        let leading = group(&[&open, &find]);
        let trailing = group(&[&info, &split]);
        for view in [&*modes as &NSView, &leading, &trailing] {
            attach(&row, view);
            view.centerYAnchor()
                .constraintEqualToAnchor_constant(&row.centerYAnchor(), -2.0)
                .setActive(true);
        }
        leading
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&row.leadingAnchor(), 12.0)
            .setActive(true);
        modes
            .centerXAnchor()
            .constraintEqualToAnchor(&row.centerXAnchor())
            .setActive(true);
        trailing
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&row.trailingAnchor(), -12.0)
            .setActive(true);
        hairline(mtm, &row)
            .bottomAnchor()
            .constraintEqualToAnchor(&row.bottomAnchor())
            .setActive(true);
        let accessory = NSTitlebarAccessoryViewController::new(mtm);
        accessory.setView(&row);
        accessory.setLayoutAttribute(NSLayoutAttribute::Bottom);
        window.addTitlebarAccessoryViewController(&accessory);
        Self {
            accessory,
            modes,
            info,
            split,
        }
    }

    pub fn sync(&self, window: &NSWindow, pane: &Pane, split: bool) {
        let open = pane.is_open();
        let welcome = !open && !split;
        window.setTitleVisibility(if welcome {
            NSWindowTitleVisibility::Hidden
        } else {
            NSWindowTitleVisibility::Visible
        });
        self.accessory.setHidden(welcome);
        self.info.setEnabled(open);
        self.modes.setHidden(!open);
        for mode in Mode::ALL {
            self.modes
                .setEnabled_forSegment(pane.can_show(mode), mode as isize);
        }
        self.modes
            .setSelectedSegment(if open { pane.mode() as isize } else { -1 });
        let s = strings();
        let (title, key, action, symbol) = if split {
            (s.close_pane, "⇧⌘\\", sel!(closePane:), "rectangle")
        } else {
            (s.split_pane, "⌘\\", sel!(splitPane:), "rectangle.split.2x1")
        };
        if self.split.action() != Some(action) {
            self.split.setImage(system_image(symbol).as_deref());
            describe_button(&self.split, title, key);
            unsafe { self.split.setAction(Some(action)) };
        }
    }
}

fn system_image(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

fn describe_button(button: &NSButton, title: &str, key: &str) {
    let hint = if key.is_empty() {
        title.to_owned()
    } else {
        format!("{title}  ({key})")
    };
    button.setToolTip(Some(&NSString::from_str(&hint)));
    button.setAccessibilityLabel(Some(&NSString::from_str(title)));
}

pub(super) fn icon_button(
    delegate: &Delegate,
    symbol: &str,
    title: &str,
    key: &str,
    action: Sel,
) -> Retained<NSButton> {
    let button = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(delegate),
            Some(action),
            delegate.mtm(),
        )
    };
    if let Some(image) = system_image(symbol) {
        button.setImage(Some(&image));
        button.setImagePosition(NSCellImagePosition::ImageOnly);
        button.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(15.0, 0.0),
        ));
        button
            .widthAnchor()
            .constraintEqualToConstant(32.0)
            .setActive(true);
    }
    button
        .heightAnchor()
        .constraintEqualToConstant(28.0)
        .setActive(true);
    button.setBordered(false);
    button.setContentTintColor(Some(&NSColor::labelColor()));
    describe_button(&button, title, key);
    button
}

pub(super) struct Welcome {
    pub view: Retained<NSStackView>,
    pub brand: Retained<NSStackView>,
}

pub(super) fn welcome_view(delegate: &Delegate, root: &NSView) -> Welcome {
    let mtm = delegate.mtm();
    let s = strings();
    let icon = NSImageView::new(mtm);
    let image = NSImage::imageNamed(ns_string!("Moru"))
        .or_else(|| NSApplication::sharedApplication(mtm).applicationIconImage());
    icon.setImage(image.as_deref());
    icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    icon.setAccessibilityElement(false);
    icon.widthAnchor()
        .constraintEqualToConstant(104.0)
        .setActive(true);
    icon.heightAnchor()
        .constraintEqualToConstant(104.0)
        .setActive(true);
    let title = NSTextField::labelWithString(ns_string!("Moru"), mtm);
    title.setFont(Some(&NSFont::systemFontOfSize_weight(30.0, 0.35)));
    let brand =
        NSStackView::stackViewWithViews(&NSArray::<NSView>::from_slice(&[&icon, &title]), mtm);
    brand.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    brand.setAlignment(NSLayoutAttribute::CenterX);
    brand.setSpacing(2.0);
    let prompt = NSTextField::labelWithString(&NSString::from_str(s.choose_file), mtm);
    prompt.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    prompt.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let action = |title: &str, symbol: &str, key: &str, action: Sel| {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(delegate),
                Some(action),
                mtm,
            )
        };
        button.setImage(system_image(symbol).as_deref());
        button.setImagePosition(NSCellImagePosition::ImageLeading);
        button.setImageHugsTitle(true);
        describe_button(&button, title, key);
        button
    };
    let open = action(s.open_file, "folder", "⌘O", sel!(openDocument:));
    open.setControlSize(NSControlSize::Large);
    open.setBezelColor(Some(&segment_indigo()));
    open.widthAnchor()
        .constraintEqualToConstant(158.0)
        .setActive(true);
    let recent = action(
        s.open_recent,
        "clock.arrow.circlepath",
        "",
        sel!(showRecentFiles:),
    );
    recent.setImagePosition(NSCellImagePosition::ImageOnly);
    recent.setControlSize(NSControlSize::Large);
    let primary =
        NSStackView::stackViewWithViews(&NSArray::<NSView>::from_slice(&[&open, &recent]), mtm);
    primary.setSpacing(8.0);
    let find = action(s.find_file, "magnifyingglass", "⌘K", sel!(findFile:));
    let ssh = action(s.ssh_menu, "terminal", "⇧⌘K", sel!(showConnections:));
    for button in [&find, &ssh] {
        button.setBordered(false);
        button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
        button
            .heightAnchor()
            .constraintEqualToConstant(28.0)
            .setActive(true);
    }
    let other =
        NSStackView::stackViewWithViews(&NSArray::<NSView>::from_slice(&[&find, &ssh]), mtm);
    other.setSpacing(20.0);
    let stack = NSStackView::stackViewWithViews(
        &NSArray::<NSView>::from_slice(&[&brand, &prompt, &primary, &other]),
        mtm,
    );
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::CenterX);
    stack.setSpacing(6.0);

    stack.setCustomSpacing_afterView(22.0, &prompt);
    stack.setCustomSpacing_afterView(10.0, &primary);
    attach(root, &stack);
    stack
        .centerXAnchor()
        .constraintEqualToAnchor(&root.centerXAnchor())
        .setActive(true);
    stack
        .centerYAnchor()
        .constraintEqualToAnchor(&root.centerYAnchor())
        .setActive(true);
    Welcome { view: stack, brand }
}

pub(super) fn empty_notice(
    parent: &NSView,
    area: &NSView,
    symbol: &str,
    message: &str,
) -> Retained<NSStackView> {
    let mtm = parent.mtm();
    let image = NSImageView::new(mtm);
    image.setAccessibilityElement(false);
    image.setImage(system_image(symbol).as_deref());
    image.setSymbolConfiguration(Some(
        &NSImageSymbolConfiguration::configurationWithPointSize_weight(30.0, -0.25),
    ));
    image.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    let label = NSTextField::labelWithString(&NSString::from_str(message), mtm);
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label.setFont(Some(&NSFont::systemFontOfSize_weight(14.0, 0.23)));
    let notice =
        NSStackView::stackViewWithViews(&NSArray::<NSView>::from_slice(&[&image, &label]), mtm);
    notice.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    notice.setAlignment(NSLayoutAttribute::CenterX);
    notice.setSpacing(10.0);
    attach(parent, &notice);
    for constraint in [
        notice
            .centerXAnchor()
            .constraintEqualToAnchor(&area.centerXAnchor()),
        notice
            .centerYAnchor()
            .constraintEqualToAnchor(&area.centerYAnchor()),
    ] {
        constraint.setActive(true);
    }
    notice.setHidden(true);
    notice
}

pub(super) fn attach(parent: &NSView, child: &NSView) {
    child.setTranslatesAutoresizingMaskIntoConstraints(false);
    parent.addSubview(child);
}

pub(super) fn fill(parent: &NSView, child: &NSView, top: f64, bottom: f64) {
    attach(parent, child);
    child
        .leadingAnchor()
        .constraintEqualToAnchor(&parent.leadingAnchor())
        .setActive(true);
    child
        .trailingAnchor()
        .constraintEqualToAnchor(&parent.trailingAnchor())
        .setActive(true);
    child
        .topAnchor()
        .constraintEqualToAnchor_constant(&parent.topAnchor(), top)
        .setActive(true);
    child
        .bottomAnchor()
        .constraintEqualToAnchor_constant(&parent.bottomAnchor(), -bottom)
        .setActive(true);
}

/// A full-width separator line inside `row`; the caller pins its top or bottom.
fn hairline(mtm: MainThreadMarker, row: &NSView) -> Retained<NSBox> {
    let rail = NSBox::new(mtm);
    rail.setBoxType(NSBoxType::Separator);
    attach(row, &rail);
    rail.leadingAnchor()
        .constraintEqualToAnchor(&row.leadingAnchor())
        .setActive(true);
    rail.trailingAnchor()
        .constraintEqualToAnchor(&row.trailingAnchor())
        .setActive(true);
    rail
}

pub(super) fn bar(
    mtm: MainThreadMarker,
    parent: &NSView,
    left: &NSView,
    right: &NSView,
    height: f64,
) -> Retained<NSView> {
    // Transparent, so the window's paper ground shows through under a hairline rail.
    let row = NSView::new(mtm);
    attach(parent, &row);
    let rail = hairline(mtm, &row);
    rail.topAnchor()
        .constraintEqualToAnchor(&row.topAnchor())
        .setActive(true);
    row.leadingAnchor()
        .constraintEqualToAnchor(&parent.leadingAnchor())
        .setActive(true);
    row.trailingAnchor()
        .constraintEqualToAnchor(&parent.trailingAnchor())
        .setActive(true);
    row.heightAnchor()
        .constraintEqualToConstant(height)
        .setActive(true);
    for view in [left, right] {
        attach(&row, view);
        view.centerYAnchor()
            .constraintEqualToAnchor(&row.centerYAnchor())
            .setActive(true);
    }
    left.leadingAnchor()
        .constraintEqualToAnchor_constant(&row.leadingAnchor(), 16.0)
        .setActive(true);
    right
        .trailingAnchor()
        .constraintEqualToAnchor_constant(&row.trailingAnchor(), -16.0)
        .setActive(true);
    left.trailingAnchor()
        .constraintLessThanOrEqualToAnchor_constant(&right.leadingAnchor(), -10.0)
        .setActive(true);
    row
}

pub(super) fn fill_below(
    parent: &NSView,
    child: &NSView,
    top: &objc2_app_kit::NSLayoutYAxisAnchor,
    bottom: f64,
) {
    attach(parent, child);
    child
        .leadingAnchor()
        .constraintEqualToAnchor(&parent.leadingAnchor())
        .setActive(true);
    child
        .trailingAnchor()
        .constraintEqualToAnchor(&parent.trailingAnchor())
        .setActive(true);
    child
        .topAnchor()
        .constraintEqualToAnchor(top)
        .setActive(true);
    child
        .bottomAnchor()
        .constraintEqualToAnchor_constant(&parent.bottomAnchor(), -bottom)
        .setActive(true);
}

/// Fades a view up from transparent; an instant swap when the user asks for reduced motion.
pub(super) fn fade_in(view: &NSView, seconds: f64) {
    if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
        view.setAlphaValue(1.0);
        return;
    }
    view.setAlphaValue(0.0);
    let changes = RcBlock::new(|context: NonNull<NSAnimationContext>| {
        // AppKit passes the current, valid animation context.
        unsafe { context.as_ref() }.setDuration(seconds);
        view.animator().setAlphaValue(1.0);
    });
    NSAnimationContext::runAnimationGroup(&changes);
}

/// The window's paper ground: warm grey-white in light mode, lacquer in dark mode.
pub(super) fn paper() -> Retained<NSColor> {
    dynamic((0.969, 0.965, 0.949), (0.090, 0.086, 0.082))
}

/// The primary button and selected segment keep white labels in both appearances.
fn segment_indigo() -> Retained<NSColor> {
    dynamic((0.184, 0.294, 0.486), (0.290, 0.408, 0.651))
}

pub(super) fn indigo() -> Retained<NSColor> {
    dynamic((0.184, 0.294, 0.486), (0.427, 0.557, 0.808))
}

fn dynamic(light: (f64, f64, f64), dark: (f64, f64, f64)) -> Retained<NSColor> {
    let srgb =
        |(r, g, b): (f64, f64, f64)| NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0);
    let (light, dark) = (srgb(light), srgb(dark));
    let provider = RcBlock::new(move |appearance: NonNull<NSAppearance>| {
        // AppKit passes the appearance it is resolving the colour for.
        let names =
            unsafe { NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) };
        let best = unsafe { appearance.as_ref() }.bestMatchFromAppearancesWithNames(&names);
        let is_dark = best.is_some_and(|name| unsafe { &*name == NSAppearanceNameDarkAqua });
        NonNull::from(if is_dark { &*dark } else { &*light })
    });
    // The copied provider retains both colours for its lifetime.
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}
