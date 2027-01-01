# Leaf

<img src="data/icons/hicolor/scalable/apps/io.github.frandavid100.leaf.svg" width="96" height="96" alt="Leaf’s blue quill and paper icon">

**Powerful documents. A clear workspace.**

Leaf brings advanced word processing to a native GNOME interface. Create richly formatted reports, navigate long documents and review changes, with everyday tools close at hand and detailed options when you need them. Keep your attention on your work.

![A guide open in Leaf, with a heron and two dragonflies on its cover and a preview of each page beside it](docs/screenshots/leaf-2026-12-main-en.png)

## More than a blank page

- **Build substantial documents:** DOCX and ODT editing, styles, tables, multilevel lists, images and basic equations.
- **Shape the page:** columns, page margins, headers, footers, page numbers and floating images with text wrapping.
- **Keep long documents manageable:** page thumbnails, heading navigation, bookmarks and movable heading sections; automatic contents, numbered captions and cross-references in DOCX.
- **Review in context:** spelling and grammar suggestions, comments with replies, and tracked changes in a dedicated sidebar.
- **Make the workspace yours:** a configurable bottom toolbar, detailed native formatting menus, tabs, light and dark appearance, and English and Spanish interfaces.
- **Finish and share:** personal templates, search and replace, autosave and recovery, PDF export and printing.

## See Leaf in action

### Find your way through complex layouts

Heading navigation alongside columns and drawings with text wrapping.

![The outline of the guide beside a two-column page, with drawings the text flows around](docs/screenshots/leaf-2026-12-layout-en.png)

### Review without losing context

Comments and language suggestions beside the document.

![A comment and two writing suggestions beside the text of the guide](docs/screenshots/leaf-2026-12-review-en.png)

### Go deeper when you need to

Detailed formatting in a native menu, here showing underline styles over a numbered list and a table.

![Leaf’s underline menu with every line style in view](docs/screenshots/leaf-2026-12-format-en.png)

*[Real application captures, approved by the maintainer. Capture details](docs/screenshots/README.md).*

## The power behind the interface

[WordCraft](https://github.com/storytold/wordcraft) provides the document engine: editing, layout, rendering and file formats. It offers many of the advanced capabilities familiar from Microsoft Word. Leaf brings that foundation into a simpler GNOME workspace, exposing more of it as each feature is integrated and tested. This is not a claim of full Microsoft Office feature parity or perfect file compatibility.

## Help it grow

Real-document testing and review by experienced developers are welcome. Automated tests do not establish complete compatibility, accessibility or comprehensive human code review. [AI assistance and validation limits](docs/AI_ASSISTANCE.md).

Contributors: work on [`main`](https://github.com/frandavid100/leaf/tree/main). [Build and contribute](CONTRIBUTING.md) · [Roadmap](ROADMAP.md) · [Release notes](docs/RELEASE_NOTES.md)

## Try Leaf

[![Get it on FlatPark](https://flatpark.org/badges/get-it-on-flatpark.svg)](https://flatpark.org/apps/io.github.frandavid100.leaf/)

[Linux installation](docs/INSTALLING.md) · [Flatpak download](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.4) · [Experimental Windows version](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.4-windows.1)

**Linux:** [download the installation file](https://dl.flatpark.org/io.github.frandavid100.leaf.flatpakref) and open it with your software manager, or install from [FlatPark](https://flatpark.org/apps/io.github.frandavid100.leaf/), to receive updates through your Flatpak software manager. You can also download the standalone `.flatpak` from [GitHub Releases](https://github.com/frandavid100/leaf/releases); those bundles are updated manually. [Installation instructions](docs/INSTALLING.md).

**Ubuntu 26.10 (amd64):** an [experimental native deb package](docs/UBUNTU.md) is also available. It uses Ubuntu’s libraries and does not require Flatpak or Snap. Updates are installed manually.

**Other x86_64 distributions:** an [experimental AppImage](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.4-appimage.1) needs glibc 2.39 or newer. It has no sandbox and is updated manually. [Instructions](docs/INSTALLING.md#experimental-appimage).

**Windows:** an [experimental installer and portable ZIP](https://github.com/frandavid100/leaf/releases/tag/v0.1.0-beta.4-windows.1) are available. Windows releases are occasional and unsigned. [Installation and limitations](docs/WINDOWS.md).

**Leaf is in beta. Use copies of important documents.** Complex document compatibility is still being tested, and other applications don't show everything Leaf can save in an ODT file; Leaf says so when it happens. [Current capabilities and limitations](PROJECT_STATUS.md).

[User guide](docs/USER_GUIDE.md) · [Report a problem](https://github.com/frandavid100/leaf/issues/new/choose) · [Testing guide](docs/TESTING.md) · [Help translate on Weblate](https://hosted.weblate.org/projects/leaf/application/) · [Translation guide](docs/TRANSLATING.md)

## Development with AI

**Built through vibe coding with ChatGPT/Codex and Claude.** The maintainer designs the interface, devising or choosing its details, where each element goes and how its mechanisms work, and tests builds; AI agents write much of the native interface, tests and packaging. [How Leaf is developed](docs/AI_ASSISTANCE.md).

Leaf is an independent project, not an official GNOME application. Free software under [GPL-3.0-or-later](LICENSE).
