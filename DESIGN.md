---
name: Moru
description: A read-only macOS file viewer with native controls and a warm paper background.
colors:
  indigo-segment: "#2F4B7C"
  indigo-segment-dark: "#4A68A6"
  indigo: "#2F4B7C"
  indigo-dark: "#6D8ECE"
  paper: "#F7F6F2"
  paper-dark: "#171615"
  ink: "#1C1B1A"
  ink-dark: "#ECE9E4"
  lattice: "#5E5248"
  lattice-dark: "#A69A8E"
  well: "#EEEDE8"
  well-dark: "#22201E"
  rule: "rgba(94, 82, 72, 0.22)"
  rule-dark: "rgba(166, 154, 142, 0.24)"
typography:
  prompt:
    fontFamily: "-apple-system (SF Pro)"
    fontSize: "13px"
    fontWeight: 400
  status:
    fontFamily: "-apple-system (SF Pro)"
    fontSize: "12px"
    fontWeight: 400
  figures:
    fontFamily: "-apple-system (SF Pro), monospaced digits"
    fontSize: "12px"
    fontWeight: 400
    fontFeature: "tnum"
  hex:
    fontFamily: "ui-monospace (SF Mono)"
    fontSize: "12px"
    fontWeight: 400
  reading:
    fontFamily: "-apple-system (SF Pro)"
    fontSize: "15px"
    fontWeight: 400
    lineHeight: 1.65
  reading-heading:
    fontFamily: "-apple-system (SF Pro)"
    fontSize: "2em"
    fontWeight: 700
    lineHeight: 1.25
  reading-code:
    fontFamily: "ui-monospace, Menlo, monospace"
    fontSize: "13px"
    fontWeight: 400
rounded:
  code: "6px"
spacing:
  chip-gap: "7px"
  pager-gap: "4px"
  bar-inset: "16px"
  toolbar-trailing: "12px"
  info-gap: "12px"
  text-inset-x: "22px"
  text-inset-y: "18px"
  toolbar: "44px"
  footer: "36px"
components:
  segment-selected:
    backgroundColor: "{colors.indigo-segment}"
    textColor: "#FFFFFF"
  status-dot:
    textColor: "{colors.indigo}"
    size: "6px"
  footer-status-row:
    backgroundColor: "{colors.paper}"
    typography: "{typography.status}"
    height: "{spacing.footer}"
    padding: "0 16px"
  toolbar-accessory:
    height: "{spacing.toolbar}"
  toolbar-icon:
    textColor: "labelColor"
  empty-mark:
    size: "104px"
  reading-code-block:
    backgroundColor: "{colors.well}"
    typography: "{typography.reading-code}"
    rounded: "{rounded.code}"
    padding: "12px 16px"
---

# Design

## Source of truth

Active as of 2026-12-16. This document covers the viewer, split panes, search, settings, SSH, and document previews. [PRODUCT.md](PRODUCT.md) defines the scope. [README.md](README.md) lists commands and file formats.

The design follows the [packaged icon](packaging/Moru.icns), [window layout](crates/moru/src/macos/window.rs), [document pane](crates/moru/src/macos/pane.rs), and [localized strings](crates/moru/src/macos/strings.rs). Local AppKit captures of sample files informed the layout. They are development checks. The project has no approved screenshot baseline or user research.

## Brand

Moru uses a warm paper background, dark ink, and indigo. The name and glass mark identify the app on the empty window. Once a file opens, its name, proxy icon, and contents take priority. The welcome message states that the viewer opens files read-only.

## Product goals

A person opening Moru for the first time can open a file directly or drop it on the window. A reader can compare files and tell which pane will receive a command. If the file fails to decode, the reader can still inspect its bytes. Local file editing is outside the viewer's scope.

## Personas and jobs

- A reader opens a PDF, image, or Markdown document and wants the page to stay legible as the window narrows.
- A developer compares a rendered table with raw source, follows a log, or inspects bytes at a known offset.
- A remote user finds a saved host, chooses a terminal or files, and checks the connection before acting on a remote item.

## Information architecture

The first window offers **Open**, **Open Recent**, **Find File**, and **SSH Connections**. The reader has a single toolbar per window. The left group opens or finds files. The middle switches the focused pane between Preview, Text, and Hex. The right group shows file information and controls the split.

Each tab holds one or two panes. A split adds a file heading above each pane. The active heading uses a heavier weight. Click a pane or use **Focus Other Pane** to switch. The window title, view switch, and menu checks follow that pane. Each footer describes its own document. The optional remote sidebar and connection bar belong to the window.

## Design principles

1. Keep document controls out of an empty window. Show available actions where the reader needs them.
2. Keep the toolbar, line numbers, split divider, and footer outside the scrolling text.
3. Use the same names, order, and shortcuts in menus and toolbar hints. Disable unavailable commands.
4. Keep paths and byte offsets distinguishable. Preserve original text for copying.

## Visual language

The front matter records the design values. Native layout uses points. Web content uses CSS pixels.

| Use | Light | Dark |
| --- | --- | --- |
| Window and reading background | `#F7F6F2` | `#171615` |
| Document ink | `#1C1B1A` | `#ECE9E4` |
| Primary button and selected segment | `#2F4B7C` | `#4A68A6` |
| Links, offsets, and active status dot | `#2F4B7C` | `#6D8ECE` |
| Secondary document text | `#5E5248` | `#A69A8E` |
| Code and table headers | `#EEEDE8` | `#22201E` |

Use system fonts and label colors for native controls. The welcome title is 30 pt. Its prompt is 13 pt. Decoded text defaults to 15 pt and supports 10 to 30 pt. Hex uses a 12 pt monospaced font. Footer numbers use 12 pt tabular figures.

Use native button shapes, SF Symbols, and system separators. The title bar shares the paper background. Settings use native tabs. SSH forms group related fields on a subtle fill. Leave window shadows to AppKit.

The document fades in over 160 ms on open. A different content view fades in over 120 ms. Hide the outgoing view immediately so a delayed animation cannot hide the current document.

## Components

- **Welcome** uses the 104 pt app image, title, read-only prompt, primary button, and adjacent history button. Secondary actions use text and symbols. A split suppresses the large brand block.
- **File drop** outlines the target pane and names the destination. An empty pane accepts the file in place. An occupied pane opens a new tab. Remove feedback on exit, cancellation, or drop.
- **Toolbar** uses a 44 pt title bar accessory. The view switch has both labels and symbols. The File and View menus use the same actions.
- **Footer** uses 36 pt height and 16 pt side insets. Show page controls only for multipage text or hex. Hide the size first under compression. The status tooltip retains it.
- **Document** uses [Markdown styles](crates/moru/src/macos/markdown.rs) and [structured layouts](crates/moru/src/macos/structured.rs). Center prose at up to 72ch with a 15 px body and 1.65 line height. Keep wide tables and code independently scrollable.
- **Find File** uses a 56 pt search row and 48 pt results. Each result shows the file icon, name, and containing folder. The bottom row reports progress or the result count.
- **File Info** shows the file icon and aligned metadata. Display the checksum on two lines and copy the full digest as a single value.
- **Keyboard Shortcuts** groups commands by menu. Readers can keep the panel open while working. Closing it leaves the document open.
- **Settings** shows the font size on a live sample. A restart note appears for language changes. External terminals disable the built-in shell and font fields.
- **SSH Connections** puts **Add** next to search. Expanded rows show the destination, authentication method, and available actions. The editor groups server and sign-in fields.

## Accessibility

Keep keyboard access to open, search, view changes, the split, and file information. Give symbol buttons localized accessibility labels and tooltips. Hide decorative symbols from the accessibility tree. Show focus with text weight or a native selection as well as color.

Aim for a minimum 4.5:1 contrast ratio for normal text. Check both appearances with increased contrast. Respect Reduce Motion for document transitions and the remote sidebar. Test the focus order with Keyboard Navigation and VoiceOver before release.

## Responsive behavior

The reader opens at 920 × 620 pt. Test it at its 660 × 320 pt minimum and with long names. A pane reserves at least 280 pt of width. Keep page controls reachable, truncate file names in the middle, and offer full paths in tooltips. Never wrap a row of hex bytes.

At 420 CSS pixels or less, reduce code and table padding. The search panel fits at most seven whole results above its status row and scrolls the rest.

## Interaction states

- **Empty** shows open and search actions. A file with zero bytes remains an open document and has its own status.
- **Loading** shows search progress and prevents activation of old matches. Distinguish an empty query, no matches, and a folder that cannot be opened. Offer the system folder picker.
- **Ready** shows the current file and a checked view command. Changing focus keeps the other pane's page and selection. On the same page, restore each text or hex selection and anchor the scroll position to the first visible character.
- **Unavailable** disables unsupported view modes and connection commands that have no session or host.
- **Error** identifies a file or input field. Preserve the previous file if a new file fails to open. For SSH input errors, place focus in the field that needs attention.
- **Disconnected** keeps the server identity visible and offers reconnection. Keep remote file operations separate from local viewing.

## Content voice

Use the Korean and English strings in `strings.rs`. Name the action in the user's language. Use an ellipsis for a command that needs more input. Distinguish **Find File** from **Find** within a document. Keep the name of an encoding, file path, or server intact.

## Implementation constraints

Target macOS 11 and later with AppKit and Rust. Keep native colors in `window.rs` and document colors in the shared stylesheet. Preserve the document web view's content policy and disabled JavaScript. Keep text and hex reads paged at 16 KiB.

Check the packaged app in Korean and English. Capture light and dark windows, fast view changes, split focus, a narrow window, a long search path, and both SSH authentication forms. Use sample files without private host details.

## Open questions

- [ ] The release owner should confirm the oldest macOS version for visual acceptance testing. Native materials and symbol rendering vary by system version.
