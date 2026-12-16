//! Files dropped on a pane open there, or in a new tab when the pane already shows one.
//!
//! NSWindow does not pass dragging messages on to its delegate, so the pane's root view takes
//! them. The markdown web view, even while hidden, takes any drag over the text and refuses it,
//! so it forwards file drops to the pane too.
use super::strings::strings;
use super::window::{indigo, paper};
use super::{Delegate, Pane};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions as Resize, NSBox, NSBoxType, NSDragOperation,
    NSDraggingDestination, NSDraggingInfo, NSFont, NSPasteboardTypeFileURL, NSResponder,
    NSTextAlignment, NSTextField, NSTitlePosition, NSView,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_pdf_kit::PDFView;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};
use std::cell::RefCell;

define_class!(
    #[unsafe(super(NSBox, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct DropOutline;

    impl DropOutline {
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, _: NSPoint) -> Option<Retained<NSView>> {
            None
        }
    }
);

pub(super) fn indicator(pane: &Pane) -> Retained<NSView> {
    let root = &pane.root;
    let mtm = root.mtm();
    let size = root.bounds().size;
    let frame = NSRect::new(
        NSPoint::new(6.0, 6.0),
        NSSize::new(size.width - 12.0, size.height - 12.0),
    );
    let outline = DropOutline::alloc(mtm).set_ivars(());
    let outline: Retained<DropOutline> = unsafe { msg_send![super(outline), initWithFrame: frame] };
    let ink = indigo();
    outline.setBoxType(NSBoxType::Custom);
    outline.setTitlePosition(NSTitlePosition::NoTitle);
    outline.setBorderWidth(2.0);
    outline.setBorderColor(&ink);
    outline.setFillColor(&ink.colorWithAlphaComponent(0.06));
    outline.setCornerRadius(12.0);
    outline.setAutoresizingMask(Resize::ViewWidthSizable | Resize::ViewHeightSizable);
    outline.setAccessibilityHidden(true);

    let s = strings();
    let message = if pane.is_open() {
        s.drop_new_tab
    } else {
        s.drop_here
    };
    let label = NSTextField::labelWithString(&NSString::from_str(message), mtm);
    label.setFont(Some(&NSFont::systemFontOfSize_weight(13.0, 0.3)));
    label.setTextColor(Some(&ink));
    label.setAlignment(NSTextAlignment::Center);
    label.sizeToFit();
    let size = label.frame().size;
    let badge = NSBox::new(mtm);
    badge.setBoxType(NSBoxType::Custom);
    badge.setTitlePosition(NSTitlePosition::NoTitle);
    badge.setBorderWidth(1.0);
    badge.setBorderColor(&ink.colorWithAlphaComponent(0.3));
    badge.setFillColor(&paper());
    badge.setCornerRadius(15.0);
    badge.setContentViewMargins(NSSize::new(14.0, 7.0));
    badge.setContentView(Some(&label));
    badge.setFrameFromContentFrame(NSRect::new(NSPoint::ZERO, size));
    if let Some(content) = outline.contentView() {
        let x = (content.bounds().size.width - badge.frame().size.width) / 2.0;
        let bottom = if pane.is_open() {
            super::window::FOOTER_HEIGHT
        } else {
            0.0
        };
        badge.setFrameOrigin(NSPoint::new(x.round(), bottom + 14.0));
        badge.setAutoresizingMask(
            Resize::ViewMinXMargin | Resize::ViewMaxXMargin | Resize::ViewMaxYMargin,
        );
        content.addSubview(&badge);
    }
    root.addSubview(&outline);
    Retained::into_super(Retained::into_super(outline))
}

struct Drag {
    delegate: Retained<Delegate>,
    indicator: RefCell<Option<Retained<NSView>>>,
}

impl Drag {
    fn new(delegate: &Delegate) -> Self {
        Self {
            delegate: delegate.retain(),
            indicator: RefCell::default(),
        }
    }

    fn enter(&self, view: &NSView, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        self.clear();
        if super::dropped_file(info).is_some() {
            if let Some(pane) = view
                .window()
                .and_then(|window| self.delegate.window_for(&window))
                .and_then(|window| window.pane_holding(view))
            {
                self.indicator.replace(Some(indicator(&pane)));
            }
        }
        self.operation()
    }

    fn operation(&self) -> NSDragOperation {
        if self.indicator.borrow().is_some() {
            NSDragOperation::Copy
        } else {
            NSDragOperation::None
        }
    }

    fn clear(&self) {
        if let Some(view) = self.indicator.take() {
            view.removeFromSuperview();
        }
    }
}

macro_rules! drop_view {
    ($name:ident $(, $base:ident)*) => {
        define_class!(
            #[unsafe(super($($base,)* NSView, NSResponder, NSObject))]
            #[thread_kind = MainThreadOnly]
            #[ivars = Drag]
            struct $name;

            unsafe impl NSObjectProtocol for $name {}

            unsafe impl NSDraggingDestination for $name {
                #[unsafe(method(draggingEntered:))]
                fn dragging_entered(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
                    self.ivars().enter(self, info)
                }

                #[unsafe(method(draggingUpdated:))]
                fn dragging_updated(&self, _: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
                    self.ivars().operation()
                }

                #[unsafe(method(draggingExited:))]
                fn dragging_exited(&self, _: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
                    self.ivars().clear();
                }

                #[unsafe(method(draggingEnded:))]
                fn dragging_ended(&self, _: &ProtocolObject<dyn NSDraggingInfo>) {
                    self.ivars().clear();
                }

                #[unsafe(method(prepareForDragOperation:))]
                fn prepare_for_drag_operation(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
                    self.ivars().clear();
                    super::dropped_file(info).is_some()
                }

                #[unsafe(method(performDragOperation:))]
                fn perform_drag_operation(&self, info: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
                    self.ivars().clear();
                    self.ivars().delegate.open_dropped(info, self)
                }

                #[unsafe(method(concludeDragOperation:))]
                fn conclude_drag_operation(&self, _: Option<&ProtocolObject<dyn NSDraggingInfo>>) {}
            }
        );
    };
}

drop_view!(PaneRoot);
drop_view!(DropWebView, WKWebView);
drop_view!(DropPdfView, PDFView);

/// A pane's root view, which opens files dropped on it. Call `accept` once it is in a window.
pub(super) fn pane_root(delegate: &Delegate) -> Retained<NSView> {
    let this = PaneRoot::alloc(delegate.mtm()).set_ivars(Drag::new(delegate));
    let this: Retained<PaneRoot> = unsafe { msg_send![super(this), init] };
    Retained::into_super(this)
}

/// Starts taking file drops on `view`.
pub(super) fn accept(view: &NSView) {
    view.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
}

/// A web view that opens files dropped on it in Moru instead of loading them.
pub(super) fn web_view(
    delegate: &Delegate,
    frame: NSRect,
    configuration: &WKWebViewConfiguration,
) -> Retained<WKWebView> {
    let this = DropWebView::alloc(delegate.mtm()).set_ivars(Drag::new(delegate));
    let this: Retained<DropWebView> =
        unsafe { msg_send![super(this), initWithFrame: frame, configuration: configuration] };
    accept(&this);
    Retained::into_super(this)
}

/// A PDF view that opens files dropped on it in Moru.
pub(super) fn pdf_view(delegate: &Delegate, frame: NSRect) -> Retained<PDFView> {
    let this = DropPdfView::alloc(delegate.mtm()).set_ivars(Drag::new(delegate));
    let this: Retained<DropPdfView> = unsafe { msg_send![super(this), initWithFrame: frame] };
    Retained::into_super(this)
}
