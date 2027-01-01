//! Stable application preference identities; no document or engine state.
#[derive(Clone, Copy)]
pub struct Tool {
    pub id: &'static str,
    pub icon: &'static str,
    pub label: &'static str,
    pub default: Placement,
}
pub fn tools(group: &str) -> Vec<Tool> {
    let definitions: &[(&str, &str, &str)] = match group {
        "paragraph" => &[
            (
                "alignment",
                "format-justify-left-symbolic",
                crate::t!("Alignment"),
            ),
            ("list", "view-list-symbolic", crate::t!("List")),
            (
                "bullets",
                "view-list-bullet-symbolic",
                crate::t!("Bulleted List"),
            ),
            (
                "numbering",
                "view-list-ordered-symbolic",
                crate::t!("Numbered List"),
            ),
            (
                "multilevel",
                "view-list-symbolic",
                crate::t!("Multilevel List"),
            ),
            ("list-remove", "edit-clear-symbolic", crate::t!("No List")),
            (
                "list-level",
                "format-indent-more-symbolic",
                crate::t!("List Level"),
            ),
            (
                "list-continue",
                "view-list-ordered-symbolic",
                crate::t!("Continue Numbering"),
            ),
            (
                "list-restart",
                "view-refresh-symbolic",
                crate::t!("Restart Numbering at 1"),
            ),
            (
                "list-start",
                "view-list-ordered-symbolic",
                crate::t!("Set Starting Number"),
            ),
            (
                "list-custom",
                "document-edit-symbolic",
                crate::t!("Customize List…"),
            ),
            ("columns", "view-dual-symbolic", crate::t!("Columns")),
            (
                "indents",
                "format-indent-more-symbolic",
                crate::t!("Indents"),
            ),
            (
                "spacing",
                "format-justify-fill-symbolic",
                crate::t!("Spacing"),
            ),
            ("borders", "view-grid-symbolic", crate::t!("Borders")),
            ("shading", "color-select-symbolic", crate::t!("Shading")),
            ("drop-cap", "drop-cap-symbolic", crate::t!("Drop Cap")),
            (
                "direction",
                "format-text-direction-symbolic",
                crate::t!("Text Direction"),
            ),
            (
                "marks",
                "format-text-plaintext-symbolic",
                crate::t!("Show Formatting Marks (¶)"),
            ),
            (
                "keepNext",
                "view-continuous-symbolic",
                crate::t!("Keep with Next"),
            ),
            (
                "keepLines",
                "view-paged-symbolic",
                crate::t!("Keep Lines Together"),
            ),
            (
                "pageBreakBefore",
                "view-dual-symbolic",
                crate::t!("Page Break Before"),
            ),
            (
                "widowControl",
                "view-wrapped-symbolic",
                crate::t!("Widow and Orphan Control"),
            ),
            ("sort", "view-sort-ascending-symbolic", crate::t!("Sort")),
            (
                "tabs",
                "format-indent-more-symbolic",
                crate::t!("Tab Stops"),
            ),
            (
                "reset",
                "edit-clear-all-symbolic",
                crate::t!("Reset Paragraph Formatting"),
            ),
            (
                "indent",
                "format-indent-more-symbolic",
                crate::t!("Increase Indent"),
            ),
            (
                "outdent",
                "format-indent-less-symbolic",
                crate::t!("Decrease Indent"),
            ),
        ],
        "text" => &[
            ("bold", "format-text-bold-symbolic", crate::t!("Bold")),
            ("italic", "format-text-italic-symbolic", crate::t!("Italic")),
            (
                "underline",
                "format-text-underline-symbolic",
                crate::t!("Underline"),
            ),
            ("size", "font-size-symbolic", crate::t!("Font Size")),
            ("ink", "text-color-symbolic", crate::t!("Text Color")),
            (
                "strike",
                "format-text-strikethrough-symbolic",
                crate::t!("Strikethrough"),
            ),
            (
                "superscript",
                "format-text-rich-symbolic",
                crate::t!("Text Position"),
            ),
            ("font", "font-select-symbolic", crate::t!("Font")),
            ("highlight", "color-select-symbolic", crate::t!("Highlight")),
            (
                "language",
                "preferences-desktop-locale-symbolic",
                crate::t!("Language"),
            ),
            ("case", "font-symbolic", crate::t!("Change Case")),
            (
                "clear",
                "edit-clear-all-symbolic",
                crate::t!("Clear Text Formatting"),
            ),
            (
                "character-spacing",
                "format-justify-fill-symbolic",
                crate::t!("Character Spacing"),
            ),
            (
                "smallCaps",
                "font-smallcaps-symbolic",
                crate::t!("Small Caps"),
            ),
            ("caps", "headings-allcap-symbolic", crate::t!("All Caps")),
            ("hidden", "view-conceal-symbolic", crate::t!("Hidden Text")),
            ("outline", "font-outline-symbolic", crate::t!("Outline")),
            ("shadow", "font-shadow-symbolic", crate::t!("Shadow")),
            ("emboss", "font-emboss-symbolic", crate::t!("Embossed")),
            ("engrave", "font-engrave-symbolic", crate::t!("Engraved")),
            (
                "text-border",
                "view-grid-symbolic",
                crate::t!("Text Border"),
            ),
            (
                "enclose",
                "font-enclose-symbolic",
                crate::t!("Enclosed Characters"),
            ),
            (
                "phonetic",
                "font-phonetic-symbolic",
                crate::t!("Phonetic Guide"),
            ),
        ],
        "elements" => &[
            // Every element comes first and at the same level. What follows are single
            // actions of one of them, for who wants them in the toolbar.
            ("image", "insert-image-symbolic", crate::t!("Image")),
            ("table", "view-grid-symbolic", crate::t!("Table")),
            (
                "shape",
                "element-shape-symbolic",
                crate::t!("Text Box or Shape"),
            ),
            ("link", "insert-link-symbolic", crate::t!("Link…")),
            ("comment", "comment-symbolic", crate::t!("Comment…")),
            ("breaks", "element-break-symbolic", crate::t!("Break")),
            (
                "symbol",
                "face-smile-symbolic",
                crate::t!("Symbols and Emoji…"),
            ),
            ("note", "element-note-symbolic", crate::t!("Note")),
            (
                "headers",
                "element-headers-symbolic",
                crate::t!("Header and Footer"),
            ),
            (
                "toc",
                "element-contents-symbolic",
                crate::t!("Table of Contents"),
            ),
            ("cite", "element-citation-symbolic", crate::t!("Citation")),
            ("bookmark", "bookmark-new-symbolic", crate::t!("Bookmark")),
            (
                "equation",
                "element-equation-symbolic",
                crate::t!("Equation…"),
            ),
            (
                "data",
                "x-office-calendar-symbolic",
                crate::t!("Date and Fields"),
            ),
            (
                "document",
                "document-new-symbolic",
                crate::t!("Another Document…"),
            ),
            (
                "insert-new-table",
                "list-add-symbolic",
                crate::t!("Insert Table…"),
            ),
            (
                "insert-new-image",
                "insert-image-symbolic",
                crate::t!("Insert Image…"),
            ),
            (
                "insert-new-toc",
                "list-add-symbolic",
                crate::t!("Insert Table of Contents…"),
            ),
            (
                "table-select-cell",
                "view-grid-symbolic",
                crate::t!("Select Cell"),
            ),
            (
                "table-select-row",
                "view-list-symbolic",
                crate::t!("Select Row"),
            ),
            (
                "table-select-column",
                "view-dual-symbolic",
                crate::t!("Select Column"),
            ),
            (
                "table-select-all",
                "view-grid-symbolic",
                crate::t!("Select Table"),
            ),
            (
                "table-insert-row-above",
                "go-up-symbolic",
                crate::t!("Insert Row Above"),
            ),
            (
                "table-insert-row-below",
                "go-down-symbolic",
                crate::t!("Insert Row Below"),
            ),
            (
                "table-insert-column-left",
                "go-previous-symbolic",
                crate::t!("Insert Column to the Left"),
            ),
            (
                "table-insert-column-right",
                "go-next-symbolic",
                crate::t!("Insert Column to the Right"),
            ),
            (
                "table-clear-cells",
                "edit-clear-symbolic",
                crate::t!("Clear Cell Contents"),
            ),
            (
                "table-delete-cell",
                "list-remove-symbolic",
                crate::t!("Delete Cell"),
            ),
            (
                "table-delete-row",
                "list-remove-symbolic",
                crate::t!("Delete Row"),
            ),
            (
                "table-delete-column",
                "list-remove-symbolic",
                crate::t!("Delete Column"),
            ),
            (
                "table-delete-all",
                "edit-delete-symbolic",
                crate::t!("Delete Table"),
            ),
            (
                "table-split-cells",
                "view-grid-symbolic",
                crate::t!("Split Cells"),
            ),
            (
                "table-split-table",
                "view-dual-symbolic",
                crate::t!("Split Table"),
            ),
            (
                "table-join",
                "view-dual-symbolic",
                crate::t!("Join with Next Table"),
            ),
            (
                "footnote",
                "format-text-rich-symbolic",
                crate::t!("Footnote"),
            ),
            ("header", "format-text-rich-symbolic", crate::t!("Header")),
            ("footer", "format-text-rich-symbolic", crate::t!("Footer")),
            (
                "fields",
                "format-text-rich-symbolic",
                crate::t!("Automatic Fields"),
            ),
            (
                "break-textWrapping",
                "view-paged-symbolic",
                crate::t!("Line Break"),
            ),
            ("break-page", "view-paged-symbolic", crate::t!("Page Break")),
            (
                "break-column",
                "view-paged-symbolic",
                crate::t!("Column Break"),
            ),
            (
                "break-nextPage",
                "view-paged-symbolic",
                crate::t!("Section Break (Next Page)"),
            ),
            (
                "break-continuous",
                "view-paged-symbolic",
                crate::t!("Section Break (Continuous)"),
            ),
            (
                "break-evenPage",
                "view-paged-symbolic",
                crate::t!("Section Break (Even Page)"),
            ),
            (
                "break-oddPage",
                "view-paged-symbolic",
                crate::t!("Section Break (Odd Page)"),
            ),
            (
                "field-page",
                "format-text-rich-symbolic",
                crate::t!("Page Number"),
            ),
            (
                "field-pages",
                "format-text-rich-symbolic",
                crate::t!("Total Pages"),
            ),
            (
                "field-author",
                "format-text-rich-symbolic",
                crate::t!("Author"),
            ),
            (
                "field-title",
                "format-text-rich-symbolic",
                crate::t!("Document Title"),
            ),
            (
                "field-filename",
                "format-text-rich-symbolic",
                crate::t!("File Name"),
            ),
            ("field-date", "format-text-rich-symbolic", crate::t!("Date")),
            ("field-time", "format-text-rich-symbolic", crate::t!("Time")),
            (
                "table-select",
                "edit-select-symbolic",
                crate::t!("Select Table Cells"),
            ),
            (
                "table-add",
                "list-add-symbolic",
                crate::t!("Insert Rows or Columns"),
            ),
            (
                "table-delete",
                "edit-delete-symbolic",
                crate::t!("Delete Rows or Columns"),
            ),
            (
                "table-merge",
                "view-grid-symbolic",
                crate::t!("Merge Cells"),
            ),
            (
                "table-split",
                "view-grid-symbolic",
                crate::t!("Split Cells or Table"),
            ),
            (
                "table-properties",
                "document-properties-symbolic",
                crate::t!("Table Properties"),
            ),
            (
                "table-description",
                "image-alt-symbolic",
                crate::t!("Table Description"),
            ),
            (
                "table-caption",
                "format-text-rich-symbolic",
                crate::t!("Table Caption"),
            ),
            (
                "table-alignment",
                "format-justify-center-symbolic",
                crate::t!("Table Alignment"),
            ),
            (
                "table-autofit",
                "view-fullscreen-symbolic",
                crate::t!("AutoFit"),
            ),
            (
                "table-distribute-columns",
                "view-grid-symbolic",
                crate::t!("Distribute Columns Evenly"),
            ),
            (
                "table-distribute-rows",
                "view-grid-symbolic",
                crate::t!("Distribute Rows Evenly"),
            ),
            (
                "table-column-width",
                "view-dual-symbolic",
                crate::t!("Column Width"),
            ),
            (
                "table-row-height",
                "view-paged-symbolic",
                crate::t!("Row Height"),
            ),
            (
                "table-auto-height",
                "view-restore-symbolic",
                crate::t!("Automatic Row Height"),
            ),
            (
                "table-header-row",
                "view-list-symbolic",
                crate::t!("Repeat as Header"),
            ),
            (
                "table-split-rows",
                "view-paged-symbolic",
                crate::t!("Allow Row to Split Across Pages"),
            ),
            (
                "cell-alignment",
                "format-justify-center-symbolic",
                crate::t!("Cell Alignment"),
            ),
            (
                "cell-direction",
                "format-text-direction-symbolic",
                crate::t!("Cell Text Direction"),
            ),
            (
                "cell-margins",
                "format-indent-more-symbolic",
                crate::t!("Cell Margins"),
            ),
            (
                "cell-shading",
                "color-select-symbolic",
                crate::t!("Cell Background"),
            ),
            (
                "table-borders",
                "view-grid-symbolic",
                crate::t!("Table Borders"),
            ),
            (
                "image-size",
                "image-x-generic-symbolic",
                crate::t!("Image Size"),
            ),
            (
                "image-spacing",
                "format-indent-more-symbolic",
                crate::t!("Space Around Image"),
            ),
            (
                "image-wrap",
                "image-wrap-square-symbolic",
                crate::t!("Text Wrapping"),
            ),
            (
                "image-position",
                "image-position-symbolic",
                crate::t!("Image Position"),
            ),
            (
                "image-move",
                "object-move-symbolic",
                crate::t!("Move with Text"),
            ),
            (
                "image-original",
                "view-restore-symbolic",
                crate::t!("Restore Original Size"),
            ),
            (
                "image-replace",
                "view-refresh-symbolic",
                crate::t!("Replace Image…"),
            ),
            (
                "image-delete",
                "edit-delete-symbolic",
                crate::t!("Delete Image"),
            ),
            (
                "image-caption",
                "format-text-rich-symbolic",
                crate::t!("Image Caption"),
            ),
            ("image-crop", "image-crop-symbolic", crate::t!("Crop Image")),
            (
                "image-border",
                "image-border-symbolic",
                crate::t!("Image Border"),
            ),
            (
                "image-transparency",
                "image-transparency-symbolic",
                crate::t!("Image Transparency"),
            ),
            (
                "image-alt",
                "image-alt-symbolic",
                crate::t!("Alternative Text"),
            ),
            (
                "image-rotate-left",
                "object-rotate-left-symbolic",
                crate::t!("Rotate Left"),
            ),
            (
                "image-rotate-right",
                "object-rotate-right-symbolic",
                crate::t!("Rotate Right"),
            ),
            (
                "image-flip-horizontal",
                "object-flip-horizontal-symbolic",
                crate::t!("Flip Horizontally"),
            ),
            (
                "image-flip-vertical",
                "object-flip-vertical-symbolic",
                crate::t!("Flip Vertically"),
            ),
            (
                "image-decorative",
                "image-decorative-symbolic",
                crate::t!("Mark as Decorative"),
            ),
        ],
        _ => &[],
    };
    definitions
        .iter()
        .map(|&(id, icon, label)| Tool {
            id,
            icon,
            label,
            default: default_placement(group, id),
        })
        .collect()
}
/// The elements of a document. Each has one tool, to insert it and to change it, that is
/// either in the toolbar or in the menu at its end, as the person chose.
pub const ELEMENTS: [&str; 15] = [
    "image", "table", "shape", "link", "comment", "breaks", "symbol", "note", "headers", "toc",
    "cite", "bookmark", "equation", "data", "document",
];
/// Where a tool is, as the person chose. Placement is presentation state and never changes
/// document content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// It never leaves the toolbar, which scrolls when there is no room.
    Always,
    /// It waits in its section of the menu at the end while there is no room.
    IfRoom,
    /// Only in the "More Options" of its section.
    More,
}
impl Placement {
    pub const ALL: [Self; 3] = [Self::Always, Self::IfRoom, Self::More];

    pub fn key(self) -> &'static str {
        match self {
            // The names that saved settings have always used.
            Self::Always => "pinned",
            Self::IfRoom => "adaptive",
            Self::More => "more",
        }
    }
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.key() == value)
    }
}
/// The placement of a tool until the person chooses another.
fn default_placement(group: &str, id: &str) -> Placement {
    match (group, id) {
        ("text", "bold" | "italic" | "underline") | ("paragraph", "alignment" | "list") => {
            Placement::Always
        }
        ("text", "size" | "ink" | "highlight" | "font" | "clear")
        | ("paragraph", "spacing" | "indents")
        | (
            "elements",
            "image" | "table" | "shape" | "link" | "comment" | "breaks" | "symbol" | "note",
        ) => Placement::IfRoom,
        _ => Placement::More,
    }
}
/// Migrate old switches while ignoring stale or duplicate tool identities.
pub fn placements(group: &str, saved: &serde_json::Value) -> Vec<(String, Placement)> {
    let tools = tools(group);
    let mut result = Vec::new();
    if let Some(saved) = saved.as_array() {
        for item in saved {
            let mode = item["placement"]
                .as_str()
                .and_then(Placement::parse)
                .or_else(|| {
                    item["visible"].as_bool().map(|on| {
                        if on {
                            Placement::IfRoom
                        } else {
                            Placement::More
                        }
                    })
                });
            if let (Some(id), Some(mode)) = (item["id"].as_str(), mode) {
                if tools.iter().any(|t| t.id == id) && !result.iter().any(|(k, _)| k == id) {
                    result.push((id.to_owned(), mode));
                }
            }
        }
    }
    for tool in tools {
        if !result.iter().any(|(id, _)| id == tool.id) {
            result.push((tool.id.into(), tool.default));
        }
    }
    result
}
/// Compatibility for saved pre-three-placement settings and regression fixtures.
pub fn normalize(group: &str, saved: &serde_json::Value) -> Vec<(String, bool)> {
    placements(group, saved)
        .into_iter()
        .map(|(id, mode)| (id, mode != Placement::More))
        .collect()
}
/// What the selection is about, when it has tools of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Subject {
    #[default]
    Text,
    Table,
    Picture,
}
/// The tools that a subject brings to the toolbar while it is selected.
pub fn own_tools(subject: Subject) -> &'static [&'static str] {
    match subject {
        Subject::Text => &[],
        // The menu with everything goes first, before the tools used most.
        Subject::Table => &[
            "table",
            "table-add",
            "table-delete",
            "table-merge",
            "table-properties",
        ],
        Subject::Picture => &[
            "image",
            "image-size",
            "image-wrap",
            "image-crop",
            "image-alt",
            "image-replace",
        ],
    }
}
/// The saved tools with, before the other elements, those of the subject. A tool that is always
/// in the toolbar stays there whatever is selected.
pub fn for_subject(
    group: &str,
    saved: Vec<(String, Placement)>,
    subject: Subject,
) -> Vec<(String, Placement)> {
    let own = own_tools(subject);
    if group != "elements" || own.is_empty() {
        return saved;
    }
    let (mut first, rest): (Vec<_>, Vec<_>) = saved
        .into_iter()
        .partition(|(id, _)| own.contains(&id.as_str()));
    first.sort_by_key(|(id, _)| own.iter().position(|own| own == id));
    for (_, mode) in &mut first {
        if *mode == Placement::More {
            *mode = Placement::IfRoom;
        }
    }
    first.extend(rest);
    first
}
