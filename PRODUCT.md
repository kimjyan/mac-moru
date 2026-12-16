# Product

<!-- impeccable:product-schema 1 -->

## Platform

macos

Moru is a native macOS file viewer. Rust calls AppKit through objc2. The minimum target is macOS 11.

## Users

- Readers open documents, images, and Markdown from Finder and compare files side by side.
- Developers inspect logs, configuration, structured data, and binaries. A file can have no extension or a misleading one.
- People who work on remote machines can open an SSH terminal and browse files over SFTP.

## Product purpose

The viewer opens a regular file read-only. The reader can inspect a preview, decoded text, or every byte of the file. Opening a file never saves changes to it.

## Positioning

One document stays open as the reader switches between its rendered content, source, and bytes. A split window lets the reader compare two documents with separate modes and page positions.

## Operating context

Files arrive through Finder, a drop, **Open**, **Open Recent**, **Find File**, or a local link in a Markdown document. A drop on an occupied pane opens another tab. A drop on an empty pane fills it.

A remote session is optional. The file viewer opens a temporary local copy of a downloaded file. Uploading, renaming, and deleting remote items are separate commands in the SFTP sidebar.

## Capabilities and constraints

- PDFKit and AppKit display PDFs and images. Quick Look handles other supported formats.
- WebKit displays Markdown, structured text, tables, archive listings, and Hangul document extracts. The document view disables JavaScript and restricts resource loading. The terminal has a separate web view.
- Text and hex read 16 KiB pages. A page that fails to decode remains available in hex.
- Local file editing and saving are outside the viewer's scope. The reader crate uses the Rust standard library alone.

## Brand commitments

Moru uses the bundle identifier `app.moru.viewer` and [the packaged icon](packaging/Moru.icns). The interface supports Korean and English. The theme follows the system unless the user chooses Light or Dark.

## Evidence on hand

[README.md](README.md) documents the commands. [DESIGN.md](DESIGN.md) describes layout, appearance, and interaction. The user groups above reflect the implemented workflows. The repository has no user study or store ranking to support comparative claims.

## Product principles

1. State the scope of each action. File commands apply to the focused pane, and remote operations name their target.
2. Keep a path to the original bytes even if a preview or text decoder fails.
3. Put the most common commands next to the content and provide keyboard equivalents.
4. Respect AppKit window behavior, system accessibility settings, and user control over folder access.
