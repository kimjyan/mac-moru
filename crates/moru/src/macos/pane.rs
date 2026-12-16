//! One document area of a window: the empty prompt, or the reader (preview, text, hex) with its
//! footer. A window shows one pane, or two side by side when split.
use super::file::{Mode, Native, OpenFile, Rendered};
use super::line_ruler::{line_range, LineRuler};
use super::settings::Settings;
use super::strings::strings;
use super::window::{
    attach, bar, empty_notice, fade_in, fill, fill_below, icon_button, indigo, markdown_view,
    paper, welcome_view, ReaderToolbar, Welcome, FOOTER_HEIGHT,
};
use super::Delegate;
use moru_reader::format_hex_with_ranges;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{sel, AllocAnyThread, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSFont, NSImage, NSImageScaling,
    NSImageSymbolConfiguration, NSImageView, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLineBreakMode, NSMenuItem, NSScrollView, NSSplitView, NSStackView, NSTextAlignment,
    NSTextField, NSTextView, NSView, NSWindow,
};
use objc2_foundation::{ns_string, NSArray, NSPoint, NSRange, NSSize, NSString, NSURL};
use objc2_pdf_kit::{PDFDocument, PDFView};
use objc2_quick_look_ui::{QLPreviewView, QLPreviewViewStyle};
use objc2_web_kit::WKWebView;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// File-open and view-switch fades, in seconds.
const REVEAL: f64 = 0.16;
const SWITCH: f64 = 0.12;

#[derive(Clone, Copy)]
struct ReadingPosition {
    first_character: usize,
    offset: NSPoint,
    selection: NSRange,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Change {
    Open,
    Switch,
    Update,
}

pub(super) struct Pane {
    pub root: Retained<NSView>,
    window: Retained<NSWindow>,
    /// The window's view switch; a pane updates it only while it has the focus.
    toolbar: Rc<ReaderToolbar>,
    heading: Retained<NSTextField>,
    heading_height: Retained<NSLayoutConstraint>,
    status_chip: Retained<NSImageView>,
    wrap_lines: Cell<bool>,
    focused: Cell<bool>,
    mode: Cell<Mode>,
    /// Whether the preview and text segments can be chosen for the open file.
    can: Cell<(bool, bool)>,
    /// The open file's URL, for the window title; kept apart from `file`, which callers borrow.
    shown_url: RefCell<Option<Retained<NSURL>>>,
    pub file: RefCell<Option<OpenFile>>,
    welcome: Welcome,
    reader: Retained<NSView>,
    empty: Retained<NSStackView>,
    scroll: Retained<NSScrollView>,
    text: Retained<NSTextView>,
    ruler: Retained<LineRuler>,
    preview: Option<Retained<QLPreviewView>>,
    /// PDFs and images, drawn here so a file dropped on them reaches the pane.
    native: Retained<NSView>,
    pdf_view: Retained<PDFView>,
    image_view: Retained<NSImageView>,
    markdown_view: Retained<WKWebView>,
    /// Base URL and markdown file URL last loaded into `markdown_view`, for its navigation policy.
    markdown_document: RefCell<(String, String)>,
    settings: Rc<Cell<Settings>>,
    line_numbers: Rc<Cell<bool>>,
    status: Retained<NSTextField>,
    positions: Cell<[Option<ReadingPosition>; Mode::ALL.len()]>,
    size: Retained<NSTextField>,
    pager: Retained<NSStackView>,
    pub page_input: Retained<NSTextField>,
    page_total: Retained<NSTextField>,
    previous: Retained<NSButton>,
    next: Retained<NSButton>,
}

impl Pane {
    pub fn new(
        delegate: &Delegate,
        window: &NSWindow,
        toolbar: Rc<ReaderToolbar>,
        parent: &NSSplitView,
        settings: Rc<Cell<Settings>>,
        line_numbers: Rc<Cell<bool>>,
    ) -> Rc<Self> {
        let mtm = delegate.mtm();
        let root = super::drop::pane_root(delegate);
        // In the window before any view inside is pinned below the title bar, or AppKit throws.
        parent.addArrangedSubview(&root);
        // Registered once in the window, where AppKit routes drags to it.
        super::drop::accept(&root);
        let heading = NSTextField::labelWithString(ns_string!("Moru"), mtm);
        heading.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        heading.setUsesSingleLineMode(true);
        heading.setAlignment(NSTextAlignment::Center);
        let slot = NSView::new(mtm);
        attach(&root, &slot);
        attach(&slot, &heading);
        let heading_height = slot.heightAnchor().constraintEqualToConstant(0.0);
        for constraint in [
            slot.topAnchor().constraintEqualToAnchor(&root.topAnchor()),
            slot.leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            slot.trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            heading
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&slot.leadingAnchor(), 12.0),
            heading
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&slot.trailingAnchor(), -12.0),
            heading
                .centerYAnchor()
                .constraintEqualToAnchor(&slot.centerYAnchor()),
            heading_height.clone(),
        ] {
            constraint.setActive(true);
        }
        let top = &slot.bottomAnchor();
        let welcome = welcome_view(delegate, &root);
        let reader = NSView::new(mtm);
        fill_below(&root, &reader, top, 0.0);
        reader.setHidden(true);

        let scroll = NSTextView::scrollableTextView(mtm);
        let text = scroll
            .documentView()
            .and_then(|view| view.downcast::<NSTextView>().ok())
            .expect("scrollableTextView contains an NSTextView");
        text.setRichText(false);
        text.setEditable(false);
        text.setSelectable(true);
        text.setUsesFindBar(true);
        text.setIncrementalSearchingEnabled(true);
        // A text view takes file drops itself; let them fall through to the pane.
        text.unregisterDraggedTypes();
        text.setTextContainerInset(NSSize::new(22.0, 18.0));
        let style = objc2_app_kit::NSMutableParagraphStyle::new();
        style.setLineSpacing(3.0);
        text.setDefaultParagraphStyle(Some(&style));
        text.setBackgroundColor(&paper());
        scroll.setBackgroundColor(&paper());
        let ruler = LineRuler::new(&scroll, &text);
        scroll.setVerticalRulerView(Some(&ruler));
        scroll.setHasVerticalRuler(true);
        scroll.setAutomaticallyAdjustsContentInsets(false);
        fill(&reader, &scroll, 0.0, FOOTER_HEIGHT);

        // Normal style embeds a read-only Quick Look view; it closes with its window.
        let preview = unsafe {
            QLPreviewView::initWithFrame_style(
                QLPreviewView::alloc(mtm),
                scroll.frame(),
                QLPreviewViewStyle::Normal,
            )
        };
        if let Some(view) = &preview {
            fill(&reader, view, 0.0, FOOTER_HEIGHT);
            view.setHidden(true);
            // Let a dropped file fall through to the pane, which opens it.
            view.unregisterDraggedTypes();
        }
        let pdf_view = super::drop::pdf_view(delegate, scroll.frame());
        unsafe {
            pdf_view.setAutoScales(true);
            pdf_view.setBackgroundColor(&paper());
        }
        let image_view = NSImageView::new(mtm);
        image_view.setImageScaling(NSImageScaling::ScaleProportionallyDown);
        image_view.setAnimates(true);
        image_view.unregisterDraggedTypes();
        // Holds the PDF or image view only while one is on screen: either view, even hidden,
        // makes AppKit refuse file drags anywhere over the pane.
        let native = NSView::new(mtm);
        fill(&reader, &native, 0.0, FOOTER_HEIGHT);
        native.setHidden(true);
        let markdown_view = markdown_view(delegate, scroll.frame());
        // The delegate outlives the window and implements the navigation policy method.
        unsafe { markdown_view.setNavigationDelegate(Some(ProtocolObject::from_ref(delegate))) };
        fill(&reader, &markdown_view, 0.0, FOOTER_HEIGHT);
        markdown_view.setHidden(true);

        let s = strings();
        let empty = empty_notice(&reader, &scroll, "doc", s.empty_file);
        let status = NSTextField::labelWithString(ns_string!(""), mtm);
        status.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        status.setContentCompressionResistancePriority_forOrientation(
            250.,
            NSLayoutConstraintOrientation::Horizontal,
        );
        status.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        status.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let status_chip = NSImageView::new(mtm);
        status_chip.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("circle.fill"),
                None,
            )
            .as_deref(),
        );
        status_chip.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(6.0, 0.0),
        ));
        status_chip.setAccessibilityElement(false);
        let kind = NSStackView::stackViewWithViews(
            &NSArray::<NSView>::from_slice(&[&status_chip, &status]),
            mtm,
        );
        kind.setSpacing(7.0);
        let size = NSTextField::labelWithString(ns_string!(""), mtm);
        size.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            12.0, 0.0,
        )));
        size.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let previous = icon_button(
            delegate,
            "chevron.left",
            s.previous,
            "",
            sel!(previousPage:),
        );
        let next = icon_button(delegate, "chevron.right", s.next, "", sel!(nextPage:));
        let page_input = NSTextField::textFieldWithString(ns_string!("1"), mtm);
        page_input.setAlignment(NSTextAlignment::Center);
        page_input.setAccessibilityLabel(Some(&NSString::from_str(s.page_number)));
        page_input.setToolTip(Some(&NSString::from_str(s.page_hint)));
        page_input
            .widthAnchor()
            .constraintEqualToConstant(50.0)
            .setActive(true);
        // Delegate implements goToPage: with the single sender argument.
        unsafe {
            page_input.setTarget(Some(delegate));
            page_input.setAction(Some(sel!(goToPage:)));
        }
        let page_total = NSTextField::labelWithString(ns_string!(""), mtm);
        for field in [&page_input, &page_total] {
            field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                12.0, 0.0,
            )));
        }
        let pager = NSStackView::stackViewWithViews(
            &NSArray::<NSView>::from_slice(&[&previous, &page_input, &page_total, &next]),
            mtm,
        );
        pager.setSpacing(4.0);
        page_total.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let info =
            NSStackView::stackViewWithViews(&NSArray::<NSView>::from_slice(&[&pager, &size]), mtm);
        info.setSpacing(12.0);
        info.setVisibilityPriority_forView(700.0, &size);
        let footer = bar(mtm, &reader, &kind, &info, FOOTER_HEIGHT);
        footer
            .bottomAnchor()
            .constraintEqualToAnchor(&reader.bottomAnchor())
            .setActive(true);

        Rc::new(Self {
            root,
            window: window.retain(),
            toolbar,
            heading,
            heading_height,
            status_chip,
            wrap_lines: Cell::new(true),
            focused: Cell::new(false),
            mode: Cell::new(Mode::Text),
            can: Cell::new((false, false)),
            shown_url: RefCell::default(),
            file: RefCell::default(),
            welcome,
            reader,
            empty,
            scroll,
            text,
            ruler,
            preview,
            native,
            pdf_view,
            image_view,
            markdown_view,
            markdown_document: RefCell::default(),
            settings,
            line_numbers,
            status,
            positions: Cell::default(),
            size,
            pager,
            page_input,
            page_total,
            previous,
            next,
        })
    }

    pub fn mode(&self) -> Mode {
        self.mode.get()
    }

    pub fn is_focused(&self) -> bool {
        self.focused.get()
    }

    pub fn window(&self) -> &NSWindow {
        &self.window
    }

    pub fn shows(&self, web: &WKWebView) -> bool {
        std::ptr::eq(&*self.markdown_view, web)
    }

    /// Takes or gives up the focus; the focused pane drives the view switch and the title.
    pub fn set_focused(&self, on: bool) {
        self.focused.set(on);
        let split = self.is_split();
        self.heading_height
            .setConstant(if split { 32.0 } else { 0.0 });
        self.heading.setHidden(!split);
        self.welcome.brand.setHidden(split);
        self.heading.setFont(Some(&NSFont::systemFontOfSize_weight(
            12.0,
            if on { 0.3 } else { 0.0 },
        )));
        self.heading.setTextColor(Some(&*if on {
            NSColor::labelColor()
        } else {
            NSColor::secondaryLabelColor()
        }));
        let tint = if on {
            indigo()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.status_chip.setContentTintColor(Some(&tint));
        self.sync_title();
        self.sync_modes();
    }

    fn is_split(&self) -> bool {
        // The pane's parent is the window's split view while the pane is shown.
        unsafe { self.root.superview() }.is_some_and(|parent| parent.subviews().count() > 1)
    }

    pub fn is_open(&self) -> bool {
        self.shown_url.borrow().is_some()
    }

    pub fn can_show(&self, mode: Mode) -> bool {
        let (preview, text) = self.can.get();
        self.is_open()
            && match mode {
                Mode::Preview => preview,
                Mode::Text => text,
                Mode::Hex => true,
            }
    }

    fn sync_modes(&self) {
        if self.focused.get() {
            self.toolbar.sync(&self.window, self, self.is_split());
        }
    }

    fn sync_title(&self) {
        let url = self.shown_url.borrow();
        let name = url.as_deref().and_then(|url| url.lastPathComponent());
        let name = name.as_deref().unwrap_or(ns_string!("Moru"));
        let empty = NSString::from_str(strings().empty_pane);
        self.heading
            .setStringValue(if url.is_some() { name } else { &empty });
        self.heading
            .setToolTip(url.as_ref().and_then(|u| u.path()).as_deref());
        if self.focused.get() {
            self.window.setRepresentedURL(url.as_deref());
            self.window.setTitle(name);
        }
    }

    /// Back to the empty prompt, as at launch. Clearing Quick Look also stops playing media.
    pub fn closed(&self) {
        if let Some(view) = &self.preview {
            unsafe { view.setPreviewItem(None) };
            view.setHidden(true);
        }
        self.clear_previews();
        self.show_native(None, None);
        self.markdown_view.setHidden(true);
        self.text.setString(ns_string!(""));
        self.reader.setHidden(true);
        self.welcome.view.setHidden(false);
        *self.shown_url.borrow_mut() = None;
        self.sync_modes();
        self.sync_title();
    }

    pub fn opened(&self, file: &OpenFile) {
        *self.shown_url.borrow_mut() = Some(file.url.clone());
        self.sync_title();
        self.welcome.view.setHidden(true);
        self.reader.setHidden(false);
        self.clear_previews();
        self.render(
            file,
            file.initial_mode(self.settings.get().markdown_preview),
            Change::Open,
        );
        self.focus_content();
    }

    pub fn focus_content(&self) {
        if !self.is_focused() || !self.is_open() || self.reader.isHiddenOrHasHiddenAncestor() {
            return;
        }
        let target: &NSView = match self.mode() {
            Mode::Text | Mode::Hex => &self.text,
            Mode::Preview if self.pdf_view.isDescendantOf(&self.native) => &self.pdf_view,
            Mode::Preview => self.shown(),
        };
        if target.acceptsFirstResponder() {
            self.window.makeFirstResponder(Some(target));
        }
    }

    /// Opens the find bar over the text or hex view.
    pub fn show_find_bar(&self) {
        // Tag 1 is NSTextFinderAction.showFindInterface.
        let item = NSMenuItem::new(self.window.mtm());
        item.setTag(1);
        self.window.makeFirstResponder(Some(&self.text));
        unsafe { self.text.performTextFinderAction(Some(&item)) };
    }

    /// Selects and flashes the line that starts at file offset `at`.
    pub fn select_line(&self, file: &OpenFile, at: u64) {
        let Some(start) = file.encoding.and_then(|e| e.units_before(&file.page, at)) else {
            return;
        };
        self.flash(line_range(&self.text.string(), start));
    }

    /// Selects the match of `query` that starts at file offset `at` and flashes it. A match that
    /// runs past the page end is selected up to the end of the page.
    pub fn select_match(&self, file: &OpenFile, at: u64, query: &str) {
        let Some(start) = file.encoding.and_then(|e| e.units_before(&file.page, at)) else {
            return;
        };
        let total = self.text.string().length();
        let start = start.min(total);
        self.flash(NSRange::new(
            start,
            query.encode_utf16().count().min(total - start),
        ));
    }

    fn flash(&self, range: NSRange) {
        self.window.makeFirstResponder(Some(&self.text));
        self.text.setSelectedRange(range);
        self.text.scrollRangeToVisible(range);
        self.text.showFindIndicatorForRange(range);
    }

    /// Shows or hides the line numbers after View > Show Line Numbers changed.
    pub fn refresh_ruler(&self) {
        let numbered = self.line_numbers.get() && self.mode() == Mode::Text;
        self.scroll.setRulersVisible(numbered);
        self.text
            .setTextContainerInset(NSSize::new(if numbered { 10.0 } else { 22.0 }, 18.0));
    }

    /// Wraps long lines at the pane edge, or lets them run on with a horizontal scroller.
    pub fn set_wrap(&self, wrap: bool) {
        let position =
            (self.is_open() && self.mode() == Mode::Text).then(|| self.reading_position());
        self.wrap_lines.set(wrap);
        self.apply_wrap();
        if let Some(position) = position {
            self.restore_position(position);
        }
    }

    fn apply_wrap(&self) {
        let wrap = self.wrap_lines.get() && self.mode() != Mode::Hex;
        let Some(container) = (unsafe { self.text.textContainer() }) else {
            return;
        };
        let far = 1.0e7;
        self.scroll.setHasHorizontalScroller(!wrap);
        self.text.setHorizontallyResizable(!wrap);
        self.text.setMaxSize(NSSize::new(far, far));
        container.setWidthTracksTextView(wrap);
        if wrap {
            let width = self.scroll.contentSize().width;
            self.text
                .setFrameSize(NSSize::new(width, self.text.frame().size.height));
        } else {
            container.setContainerSize(NSSize::new(far, far));
        }
        // Re-lays out text already shown so the change takes effect without reopening the file.
        self.text.sizeToFit();
    }

    /// Shows a reread file in the same view, keeping the scroll position or following the end.
    pub fn reloaded(&self, file: &OpenFile) {
        let clip = self.scroll.contentView();
        let visible = clip.documentVisibleRect();
        let height = self.text.frame().size.height;
        let at_end = visible.origin.y + visible.size.height >= height - 1.0;
        self.clear_previews();
        self.display(file, self.mode());
        if let Some(view) = self.preview.as_ref().filter(|view| !view.isHidden()) {
            // The item URL is unchanged, so Quick Look must be told to read it again.
            unsafe { view.refreshPreviewItem() };
        }
        if at_end {
            let end = self.text.string().length();
            self.text.scrollRangeToVisible(NSRange::new(end, 0));
        } else {
            clip.scrollToPoint(visible.origin);
            self.scroll.reflectScrolledClipView(&clip);
        }
    }

    fn clear_previews(&self) {
        unsafe { self.pdf_view.setDocument(None) };
        self.clear_rendered();
    }

    pub fn clear_rendered(&self) {
        if !self.markdown_document.take().1.is_empty() {
            unsafe {
                self.markdown_view
                    .loadHTMLString_baseURL(ns_string!(""), None)
            };
        }
    }

    pub fn switch_mode(&self, file: &OpenFile, mode: Mode) {
        if self.mode() != Mode::Preview {
            let mut positions = self.positions.get();
            positions[self.mode() as usize] = Some(self.reading_position());
            self.positions.set(positions);
        }
        self.render(file, mode, Change::Switch);
    }

    pub fn display(&self, file: &OpenFile, requested: Mode) {
        self.render(file, requested, Change::Update);
    }

    fn render(&self, file: &OpenFile, requested: Mode, change: Change) {
        if change != Change::Switch {
            self.positions.take();
        }
        let decoded = file
            .encoding
            .and_then(|encoding| encoding.decode(&file.page));
        let native = file.native_preview();
        let empty = file.byte_len() == 0;
        let can_preview =
            !empty && (self.preview.is_some() || file.rendered.is_some() || native.is_some());
        let old = self.shown();
        let mode = match requested {
            Mode::Preview if !can_preview && decoded.is_some() => Mode::Text,
            Mode::Preview if !can_preview => Mode::Hex,
            Mode::Text if decoded.is_none() => Mode::Hex,
            other => other,
        };
        if self.mode.replace(mode) != mode {
            self.apply_wrap();
        }
        self.can.set((can_preview, decoded.is_some()));
        self.sync_modes();
        let show_preview = mode == Mode::Preview;
        let source = file.rendered.as_ref().filter(|_| show_preview);
        let native = native.filter(|_| show_preview && source.is_none());
        let pdf = (native == Some(Native::Pdf))
            .then(|| unsafe {
                self.pdf_view
                    .document()
                    .or_else(|| PDFDocument::initWithURL(PDFDocument::alloc(), &file.url))
            })
            .flatten();
        let image = (native == Some(Native::Image))
            .then(|| NSImage::initWithContentsOfURL(NSImage::alloc(), &file.url))
            .flatten();
        // Files PDFKit or NSImage cannot read still get Quick Look.
        let show_quick_look = show_preview && source.is_none() && pdf.is_none() && image.is_none();
        self.show_native(pdf.as_deref(), image.as_deref());
        if let Some(view) = &self.preview {
            // NSURL conforms to QLPreviewItem. Clearing the item also stops media on a mode change.
            if show_quick_look || !view.isHidden() {
                unsafe {
                    view.setPreviewItem(
                        show_quick_look.then(|| ProtocolObject::from_ref(&*file.url)),
                    )
                };
            }
            view.setHidden(!show_quick_look);
        }
        if let Some(rendered) = source.filter(|_| self.markdown_document.borrow().1.is_empty()) {
            let html = rendered.html(self.settings.get().allow_remote_images);
            let base = matches!(rendered, Rendered::Markdown(_))
                .then(|| file.url.URLByDeletingLastPathComponent())
                .flatten();
            let text = |url: Option<Retained<NSString>>| url.map(|u| u.to_string());
            *self.markdown_document.borrow_mut() = (
                text(base.as_deref().and_then(|url| url.absoluteString()))
                    .unwrap_or_else(|| "about:blank".to_owned()),
                text(file.url.absoluteString()).unwrap_or_default(),
            );
            unsafe {
                self.markdown_view
                    .loadHTMLString_baseURL(&NSString::from_str(&html), base.as_deref())
            };
        }
        self.markdown_view.setHidden(source.is_none());
        self.empty.setHidden(!empty);
        self.scroll.setHidden(show_preview);
        self.refresh_ruler();
        if !show_preview {
            let mut columns = Vec::new();
            let (content, font) = if mode == Mode::Text {
                (
                    decoded.unwrap_or_default(),
                    NSFont::systemFontOfSize(self.settings.get().text_font_size),
                )
            } else {
                (
                    format_hex_with_ranges(
                        file.page.bytes(),
                        file.page.offset(),
                        |address, ascii| {
                            columns.push((NSRange::from(address), NSRange::from(ascii)));
                        },
                    ),
                    NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0),
                )
            };
            if mode == Mode::Text {
                let lines = content.matches('\n').count() as u64;
                self.ruler.show(file.first_line, lines);
            }
            self.text.setString(&NSString::from_str(&content));
            self.text.setFont(Some(&font));
            self.text.setTextColor(Some(&NSColor::textColor()));
            if mode == Mode::Hex {
                shade_hex(&self.text, &columns);
            }
            if let Some(position) = self.positions.get()[mode as usize] {
                self.restore_position(position);
            } else {
                self.text.setSelectedRange(NSRange::new(0, 0));
                self.text.scrollRangeToVisible(NSRange::new(0, 0));
            }
        }
        let shown = self.shown();
        if change == Change::Open {
            fade_in(shown, REVEAL);
        } else if !std::ptr::eq(old, shown) {
            fade_in(shown, SWITCH);
        }

        let s = strings();
        // Quick Look is showing the file as a document, so name its kind rather than "binary".
        let kind = match (file.byte_len(), mode, file.encoding) {
            (0, _, _) => s.empty_file.to_owned(),
            _ if source.is_some() => source.map(Rendered::label).unwrap_or_default().to_owned(),
            (_, Mode::Preview, _) => file
                .kind_name()
                .unwrap_or_else(|| s.mode_preview.to_owned()),
            (_, Mode::Text, Some(encoding)) => encoding.label().to_owned(),
            (_, Mode::Hex, _) if requested == Mode::Text => s.hex_page.to_owned(),
            (_, _, Some(encoding)) => encoding.label().to_owned(),
            _ => s.binary.to_owned(),
        };
        let kind = NSString::from_str(&kind);
        self.status.setStringValue(&kind);
        let detail = format!("{kind} · {}", (s.bytes)(file.byte_len()));
        self.status.setToolTip(Some(&NSString::from_str(&detail)));
        self.size
            .setStringValue(&NSString::from_str(&(s.bytes)(file.byte_len())));
        self.pager.setHidden(show_preview || file.page_count() == 1);
        self.set_page_number(file.page_number());
        self.page_total
            .setStringValue(&NSString::from_str(&format!("/ {}", file.page_count())));
        self.previous.setEnabled(file.page_number() > 1);
        self.next.setEnabled(file.page_number() < file.page_count());
    }

    /// Puts the PDF or image view on screen, or takes both off when neither is given.
    fn show_native(&self, pdf: Option<&PDFDocument>, image: Option<&NSImage>) {
        for (view, on) in [
            (&**self.pdf_view as &NSView, pdf.is_some()),
            (&self.image_view, image.is_some()),
        ] {
            if !on {
                view.removeFromSuperview();
            } else if !view.isDescendantOf(&self.native) {
                fill(&self.native, view, 0.0, 0.0);
            }
        }
        self.native.setHidden(pdf.is_none() && image.is_none());
        if let Some(document) = pdf.filter(|_| unsafe { self.pdf_view.document().is_none() }) {
            self.root.layoutSubtreeIfNeeded();
            unsafe {
                self.pdf_view.setDocument(Some(document));
                if !document.isLocked() && document.pageCount() > 0 {
                    if let Some(first) = document.pageAtIndex(0) {
                        self.pdf_view.goToPage(&first);
                    }
                }
            }
        }
        self.image_view.setImage(image);
    }

    /// The content view on screen: markdown, Quick Look, or the text/hex scroll view.
    fn shown(&self) -> &NSView {
        match &self.preview {
            _ if !self.markdown_view.isHidden() => &self.markdown_view,
            _ if !self.native.isHidden() => &self.native,
            Some(view) if !view.isHidden() => view,
            _ => &self.scroll,
        }
    }

    pub fn markdown_document(&self) -> (String, String) {
        self.markdown_document.borrow().clone()
    }

    /// Changes only the font, so the reading position and selection stay put.
    pub fn set_text_font_size(&self, size: f64) {
        if self.mode() != Mode::Text || !self.is_open() {
            return;
        }
        let position = self.reading_position();
        self.text.setFont(Some(&NSFont::systemFontOfSize(size)));
        self.restore_position(position);
    }

    fn reading_position(&self) -> ReadingPosition {
        let first_character = self
            .text
            .characterIndexForInsertionAtPoint(self.text.visibleRect().origin);
        let mut offset = self.scroll.contentView().documentVisibleRect().origin;
        // Measure from the same character even when another view changes the font or pane width.
        offset.y -= self.line_top(first_character);
        ReadingPosition {
            first_character,
            offset,
            selection: self.text.selectedRange(),
        }
    }

    fn restore_position(&self, position: ReadingPosition) {
        self.text.setSelectedRange(position.selection);
        self.scroll.layoutSubtreeIfNeeded();
        let clip = self.scroll.contentView();
        let mut origin = position.offset;
        origin.y += self.line_top(position.first_character);
        clip.scrollToPoint(origin);
        self.scroll.reflectScrolledClipView(&clip);
    }

    fn line_top(&self, character: usize) -> f64 {
        if character >= self.text.string().length() {
            return 0.0;
        }
        let Some(layout) = (unsafe { self.text.layoutManager() }) else {
            return 0.0;
        };
        let glyph = layout.glyphIndexForCharacterAtIndex(character);
        // TextKit accepts a null out parameter when only the line rectangle is needed.
        let line = unsafe {
            layout.lineFragmentRectForGlyphAtIndex_effectiveRange(glyph, std::ptr::null_mut())
        };
        line.origin.y + self.text.textContainerOrigin().y
    }

    pub fn set_page_number(&self, number: u64) {
        self.page_input
            .setStringValue(&NSString::from_str(&number.to_string()));
    }
}

/// Hex rows are ASCII, so a byte offset is also a TextKit UTF-16 index. Temporary ink
/// keeps the original plain text intact for selection, searching and copying.
fn shade_hex(text: &NSTextView, columns: &[(NSRange, NSRange)]) {
    let Some(layout) = (unsafe { text.layoutManager() }) else {
        return;
    };
    let address = indigo();
    let ascii = NSColor::secondaryLabelColor();
    for &(offset, printable) in columns {
        for (color, range) in [(&address, offset), (&ascii, printable)] {
            // NSForegroundColorAttributeName takes an NSColor.
            unsafe {
                layout.addTemporaryAttribute_value_forCharacterRange(
                    objc2_app_kit::NSForegroundColorAttributeName,
                    color,
                    range,
                )
            };
        }
    }
}
