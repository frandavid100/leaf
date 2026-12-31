use super::*;

// Keep raster pixels separate from GTK's logical layout units.
pub(super) mod page_paintable {
    use super::*;
    use gdk::subclass::prelude::*;
    /// Rows a page is cut into for a graphics card. Not a power of two: see
    /// `update_page_screen`.
    const TILE: u32 = 248;
    /// Pieces drawn over a page before it is worth drawing it whole again.
    const MAX_PATCHES: usize = 8;
    /// Who draws the page on screen.
    #[derive(Clone, Copy, Default, PartialEq)]
    pub enum Drawing {
        #[default]
        Card,
        /// Cairo. For any change in the window, however small, GTK copies the whole of each
        /// texture in it, so pages are Cairo pictures then: only the part that changes is read.
        Software,
    }
    impl Drawing {
        pub fn of(widget: &impl IsA<gtk::Widget>) -> Self {
            let renderer = widget.native().and_then(|n| n.renderer());
            if renderer.is_some_and(|r| r.is::<gtk::gsk::CairoRenderer>()) {
                Self::Software
            } else {
                Self::Card
            }
        }
    }
    enum Pixels {
        Texture(gdk::MemoryTexture),
        Surface(gtk::cairo::ImageSurface),
    }
    /// Some rows of the page's raster.
    struct Piece {
        pixels: Pixels,
        top: u32,
        rows: u32,
        /// How it is drawn. The same one each time, so GTK knows that nothing changed.
        node: Option<gtk::gsk::RenderNode>,
    }
    impl Piece {
        fn new(pixels: Pixels, top: u32, rows: u32) -> Self {
            Self {
                pixels,
                top,
                rows,
                node: None,
            }
        }
        fn node(&mut self, width: f64, scale: f64) -> Option<gtk::gsk::RenderNode> {
            if self.node.is_none() {
                let (top, rows) = (f64::from(self.top) * scale, f64::from(self.rows) * scale);
                let bounds = gtk::graphene::Rect::new(0.0, top as f32, width as f32, rows as f32);
                self.node = match &self.pixels {
                    Pixels::Texture(texture) => {
                        Some(gtk::gsk::TextureNode::new(texture, &bounds).upcast())
                    }
                    Pixels::Surface(surface) => {
                        let node = gtk::gsk::CairoNode::new(&bounds);
                        let cr = node.draw_context();
                        cr.translate(0.0, top);
                        cr.scale(width / f64::from(surface.width().max(1)), scale);
                        cr.set_source_surface(surface, 0.0, 0.0).ok()?;
                        cr.source().set_extend(gtk::cairo::Extend::Pad);
                        cr.rectangle(
                            0.0,
                            0.0,
                            f64::from(surface.width()),
                            f64::from(surface.height()),
                        );
                        cr.fill().ok()?;
                        Some(node.upcast())
                    }
                };
            }
            self.node.clone()
        }
    }
    /// The image in pieces of at most `rows` rows, or in one for Cairo.
    fn pieces(
        image: wordcraft_gnome::PageImage,
        first: u32,
        rows: u32,
        drawing: Drawing,
    ) -> Vec<Piece> {
        if drawing == Drawing::Software {
            let (width, height) = (image.width as i32, image.height as i32);
            return match gtk::cairo::ImageSurface::create_for_data(
                cairo_pixels(image.rgba),
                gtk::cairo::Format::ARgb32,
                width,
                height,
                width * 4,
            ) {
                Ok(surface) => vec![Piece::new(Pixels::Surface(surface), first, height as u32)],
                Err(_) => Vec::new(),
            };
        }
        textures(image, rows)
            .into_iter()
            .map(|(texture, top)| {
                let rows = texture.height() as u32;
                Piece::new(Pixels::Texture(texture), first + top, rows)
            })
            .collect()
    }
    #[derive(Default)]
    pub struct Raster {
        /// The page as it was drawn, from top to bottom.
        tiles: Vec<Piece>,
        /// The rows drawn again since, in order. Each one's edges are as in what it covers, so
        /// no joint shows whatever size the page is shown at.
        patches: Vec<Piece>,
        /// The size the page was drawn at.
        pixels: (u32, u32),
        /// The size it is shown at, and the pixels of the raster to each of its units.
        shown: (i32, i32),
        density: u32,
        drawing: Drawing,
        /// The size its nodes are for.
        drawn: (f64, f64),
    }
    /// The image with its last column and row repeated up to a size. A page shown at whole units
    /// may lack a pixel of them on a dense screen; stretching it to fit would blur its text.
    fn filled(
        image: wordcraft_gnome::PageImage,
        width: u32,
        height: u32,
    ) -> wordcraft_gnome::PageImage {
        let (old, new) = (image.width as usize * 4, width as usize * 4);
        if new < old || height < image.height || (new, height) == (old, image.height) || old == 0 {
            return image;
        }
        let mut rgba = Vec::with_capacity(new * height as usize);
        for row in image.rgba.chunks_exact(old) {
            rgba.extend_from_slice(row);
            for _ in image.width..width {
                rgba.extend_from_slice(&row[old - 4..]);
            }
        }
        for _ in image.height..height {
            rgba.extend_from_within(rgba.len() - new..);
        }
        wordcraft_gnome::PageImage {
            width,
            height,
            rgba,
            ..image
        }
    }
    mod imp {
        use super::*;
        #[derive(Default)]
        pub struct PagePaintable {
            pub(super) data: RefCell<Raster>,
        }
        #[glib::object_subclass]
        impl ObjectSubclass for PagePaintable {
            const NAME: &'static str = "LeafPagePaintable";
            type Type = super::PagePaintable;
            type Interfaces = (gdk::Paintable,);
        }
        impl ObjectImpl for PagePaintable {}
        impl PaintableImpl for PagePaintable {
            fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
                let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                    return;
                };
                let mut data = self.data.borrow_mut();
                let data = &mut *data;
                let resized = std::mem::replace(&mut data.drawn, (width, height));
                let rows = data.shown.1.max(1) as u32 * data.density.max(1);
                let scale = height / f64::from(rows);
                for piece in data.tiles.iter_mut().chain(&mut data.patches) {
                    if resized != (width, height) {
                        piece.node = None;
                    }
                    if let Some(node) = piece.node(width, scale) {
                        snapshot.append_node(node);
                    }
                }
            }
            fn intrinsic_width(&self) -> i32 {
                self.data.borrow().shown.0
            }
            fn intrinsic_height(&self) -> i32 {
                self.data.borrow().shown.1
            }
            fn intrinsic_aspect_ratio(&self) -> f64 {
                let (w, h) = self.data.borrow().shown;
                f64::from(w) / f64::from(h.max(1))
            }
            fn flags(&self) -> gdk::PaintableFlags {
                gdk::PaintableFlags::SIZE
            }
        }
    }
    glib::wrapper! {pub struct PagePaintable(ObjectSubclass<imp::PagePaintable>) @implements gdk::Paintable;}
    // Diagnostic sample of the actual installed GTK paintable, not a fresh render.
    pub fn paper_pixel(paintable: &gdk::Paintable) -> [u8; 4] {
        let p = paintable.downcast_ref::<PagePaintable>().unwrap();
        let mut data = p.imp().data.borrow_mut();
        let node = data.tiles[0].node(100.0, 1.0).unwrap();
        data.tiles[0].node = None;
        let mut pixel = gtk::cairo::ImageSurface::create(gtk::cairo::Format::ARgb32, 1, 1).unwrap();
        node.draw(&gtk::cairo::Context::new(&pixel).unwrap());
        let [b, g, r, a] = pixel.data().unwrap()[..4].try_into().unwrap();
        [b, g, r, a]
    }
    pub fn new(
        image: wordcraft_gnome::PageImage,
        width: i32,
        height: i32,
        drawing: Drawing,
    ) -> PagePaintable {
        let paintable: PagePaintable = glib::Object::new();
        let raster = Raster::new(image, width, height, drawing);
        paintable.imp().data.replace(raster);
        paintable
    }
    impl Raster {
        fn new(
            image: wordcraft_gnome::PageImage,
            width: i32,
            height: i32,
            drawing: Drawing,
        ) -> Self {
            let pixels = (image.width, image.height);
            let shown = (width.max(1) as u32, height.max(1) as u32);
            let density = pixels.0.div_ceil(shown.0).max(1);
            let image = filled(image, shown.0 * density, shown.1 * density);
            // A small page is drawn at once: its joints would show where it is made to fit.
            let small = image.height <= 2 * TILE + 8 && !image.height.is_power_of_two();
            let rows = if small { image.height } else { TILE };
            Self {
                tiles: pieces(image, 0, rows, drawing),
                patches: Vec::new(),
                pixels,
                shown: (width, height),
                density,
                drawing,
                drawn: (0.0, 0.0),
            }
        }
    }
    impl PagePaintable {
        /// Show another whole raster of a page of the same size, if this is one. Another
        /// paintable would have GTK measure the window again, which also brings the scroll bar
        /// back for a while when the pointer is over the page.
        pub fn replace(
            &self,
            image: wordcraft_gnome::PageImage,
            size: (i32, i32),
            drawing: Drawing,
        ) -> Result<(), wordcraft_gnome::PageImage> {
            {
                let mut data = self.imp().data.borrow_mut();
                if (data.shown, data.pixels) != (size, (image.width, image.height)) {
                    return Err(image);
                }
                let old =
                    std::mem::replace(&mut *data, Raster::new(image, size.0, size.1, drawing));
                // GTK still holds what it drew with the old pixels, and Cairo copies them for it
                // if they go before that does.
                glib::timeout_add_local_once(std::time::Duration::from_millis(100), || drop(old));
            }
            self.invalidate_contents();
            Ok(())
        }
        pub fn pixels(&self) -> (i32, i32) {
            let (w, h) = self.imp().data.borrow().pixels;
            (w as i32, h as i32)
        }
        /// Whether some rows can still be drawn over the page.
        pub fn can_patch(&self) -> bool {
            self.imp().data.borrow().patches.len() < MAX_PATCHES
        }
        /// Show `image` over the page's rows from `first` on.
        pub fn patch(&self, first: u32, image: wordcraft_gnome::PageImage) {
            {
                let mut data = self.imp().data.borrow_mut();
                debug_assert_eq!(data.pixels.0, image.width);
                let columns = data.shown.0.max(1) as u32 * data.density;
                let rows = data.shown.1.max(1) as u32 * data.density;
                let last = first + image.height == data.pixels.1;
                let height = if last { rows - first } else { image.height };
                let image = filled(image, columns, height);
                let end = first + image.height;
                data.patches
                    .retain(|p| p.top < first || p.top + p.rows > end);
                let (rows, drawing) = (image.height, data.drawing);
                data.patches.extend(pieces(image, first, rows, drawing));
            }
            self.invalidate_contents();
        }
    }
}
pub(super) fn sync_raster_scale(ui: &Rc<Ui>) {
    let density = ui.document_box.scale_factor().max(1);
    let Ok(mut current) = ui.current.try_borrow_mut() else {
        return;
    };
    let Some(doc) = current.as_mut() else {
        return;
    };
    if doc.raster_scale == density {
        return;
    }
    doc.shown_pages.clear();
    for i in doc.painted_pages.drain() {
        doc.pages[i].set_paintable(None::<&gdk::Paintable>);
    }
    doc.shown_thumbs.clear();
    for i in doc.painted_thumbs.drain() {
        doc.thumbs[i].set_paintable(None::<&gdk::Paintable>);
    }
    doc.raster_scale = density;
}
pub(super) fn hidpi_assert(ui: &Rc<Ui>, zoom: f32) {
    let current = ui.current.borrow();
    let d = current.as_ref().unwrap();
    assert_eq!(d.raster_scale, ui.document_box.scale_factor());
    assert!((d.zoom - zoom).abs() < 0.001);
    assert!(!d.painted_pages.is_empty());
    assert!(!d.painted_thumbs.is_empty());
    for &i in &d.painted_pages {
        let p = d.pages[i]
            .paintable()
            .unwrap()
            .downcast::<page_paintable::PagePaintable>()
            .unwrap();
        let (w, h) = d.sizes[i];
        let density = d.raster_scale as f32;
        assert_eq!(
            p.pixels(),
            (
                (w * zoom * density).ceil() as i32,
                (h * zoom * density).ceil() as i32
            )
        );
        assert_eq!(p.intrinsic_width(), (w * zoom).ceil() as i32);
        assert_eq!(p.intrinsic_height(), (h * zoom).ceil() as i32);
        assert!(
            (d.page_frames[i].width() as f32 - w * zoom).abs() < 3.0,
            "raster density changed page allocation"
        );
    }
    for &i in &d.painted_thumbs {
        let p = d.thumbs[i]
            .paintable()
            .unwrap()
            .downcast::<page_paintable::PagePaintable>()
            .unwrap();
        let (w, h) = d.sizes[i];
        let density = d.raster_scale as f32;
        assert_eq!(
            p.pixels(),
            (
                (w * viewer_layout::thumbnail_scale(w) * density).ceil() as i32,
                (h * viewer_layout::thumbnail_scale(w) * density).ceil() as i32
            )
        );
        assert_eq!(
            p.intrinsic_width(),
            (w * viewer_layout::thumbnail_scale(w)).ceil() as i32
        );
    }
}
