# Hatch Manager Guide (Format)

The window shows these pages offline, as its F1 Help. They use the format of Spatial Drawing Board's Help topics, so that both apps can share them.

- One topic is one file, with `id`, `title`, `commands`, `keywords`, and `related` at the top. An id never changes: links use it.
- Files sort by name. A new file also needs a line in `rust/crates/hatch_manager_ui/src/help.rs`; a test finds a page that is missing there.
- Markdown in use: `##` and `###` headings, paragraphs, `**bold**`, `` `code` ``, numbered lists, bullets, tables, and links such as `[Extend](topic:hatch.draw_a_tile)`. No pictures, no HTML, and no lists inside lists.
- What is only true in AutoCAD goes under "In AutoCAD".
- Describe only what the app does today. Title Case headings, plain short words, Oxford commas, and no em dashes.
