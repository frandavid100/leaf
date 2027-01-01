# Using Leaf

Leaf creates and edits Word and OpenDocument files. It is experimental: try it with copies, and
check important files in another editor. The [Spanish guide](USER_GUIDE_ES.md) has more detail.

## Open and save

- The main menu, in the sidebar, opens documents and lists the recent ones.
  A new tab also shows them in the sidebar, after the documents to recover and the templates, with
  their first page. Ctrl+O opens the file chooser. A document that is already open shows its tab.
- The dot beside the name means that there are unsaved changes. The folder is under the name.
- Ctrl+S saves. Ctrl+Shift+S saves a copy: choose Word (DOCX), OpenDocument (ODT), RTF or
  Markdown in the list.
- Leaf always keeps a recovery copy of unsaved work. To write to the file itself as you type,
  turn on **Preferences › Save Automatically**.
- Markdown and RTF files are saved in the same file. If the format has no place for part of the
  document, such as images in Markdown, Leaf says which before saving and offers to save a Word
  document instead. Saving automatically leaves nothing out without asking.
- Web pages, plain text and older Word files open as new documents, and the original stays as it is.
- ODT files keep the whole document for Leaf. Other applications may not show some parts: a button
  in the header says which. To share a document like that, use DOCX.
- The document menu, with three dots, has Undo and Redo, Export (PDF and other formats), Print,
  Page Setup and Document Properties in one window, the zoom, **File** (rename, duplicate, template, password) and **Tools** (word count,
  go to page, compare versions, clean up text, reduce image size). Page Setup has the paper, the
  margins, the background and the columns of the selected text.

## Tabs and windows

Ctrl+T opens a tab and Ctrl+Shift+N a window. Drag a tab out to make a window of it, or
right-click it to move, duplicate or close it. Ctrl+Shift+T reopens a closed tab. Ctrl+Q quits
and asks about unsaved changes. In full screen (F11), move the pointer to the top or the bottom
to show the bars.

## Format

- The bottom toolbar has the style and the usual tools. With the cursor in a table or a picture
  selected, it adds the tools for them.
- Every tool has one of three places. **Always in the Toolbar**: it never leaves it, and the
  toolbar scrolls if the window is too narrow. **If There Is Room**: it waits in the menu at the end
  of the toolbar while it does not fit. **In More Options**: for what is seldom used. That menu has a
  section for the text, one for the paragraph and one for the elements, each with its own More
  Options. Choose the places in **Customize Toolbar**.
- Every element has one menu, to insert it and to change it: images, tables, shapes, links,
  comments, notes, headers and footers, breaks, contents, bookmarks, equations, symbols, dates and
  other documents. What cannot be used at the cursor is greyed out.
- The menus of **Image** and **Table** have a submenu for each subject, such as Size or Rows and
  Columns. The alignment buttons of the toolbar also move the selected image.
- The pin in a format panel keeps it open. In a narrow window, panels open at the bottom.
- Right-click the text, a table or a picture for its own commands.
- **Order**, in the menu of a floating picture or a shape, puts it in front of the others or behind
  them. Shift+click selects several, to move or delete them together, or to **Group** them into one;
  **Ungroup** separates them again. Pictures in line with the text have to be floating first.
- Undo and Redo are also in the header; their arrows open the history.
- Measurements are in centimetres, or in inches where they are usual.

## Sidebar

F9 shows or hides it. The list at its top chooses between **Pages**, the thumbnails, and
**Structure**, the headings, tables, images and bookmarks. **Review** has the comments, corrections and suggested changes. Ctrl+F searches
and Ctrl+H replaces.

To suggest changes instead of making them, choose **Suggest** in the document menu. The header
shows it while it is on.

## Shortcuts and help

**Keyboard Shortcuts**, in the main menu, has the whole list (Ctrl+?). F6 moves between the
document, the sidebar and the toolbar. Ctrl+Shift+A clears the selection.
**About Leaf** has the news of each version and the details to include when you
[report a problem](https://github.com/frandavid100/leaf/issues).
