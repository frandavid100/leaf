use super::*;

// Keep raster pixels separate from GTK's logical layout units.
pub(super) mod page_paintable {
    use super::*;
    use gdk::subclass::prelude::*;
    /// Rows a page is cut into for the screen. Without a graphics card, GTK copies a whole
    /// picture to draw any part of it. Not a power of two: see `update_page_screen`.
    const TILE: u32 = 248;
    /// Pieces drawn over a page before it is worth drawing it whole again.
    const MAX_PATCHES: usize = 8;
    /// A texture and the row of the page's raster where it starts.
    type Piece = (gdk::MemoryTexture, u32);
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
                let data = self.data.borrow();
                let Some(snapshot) = snapshot.downcast_ref::<gtk::Snapshot>() else {
                    return;
                };
                let rows = data.shown.1.max(1) as u32 * data.density.max(1);
                let scale = height / f64::from(rows);
                for (texture, top) in data.tiles.iter().chain(&data.patches) {
                    let bounds = gtk::graphene::Rect::new(
                        0.0,
                        (f64::from(*top) * scale) as f32,
                        width as f32,
                        (f64::from(texture.height()) * scale) as f32,
                    );
                    snapshot.append_texture(texture, &bounds);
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
        let data = p.imp().data.borrow();
        let texture = &data.tiles[0].0;
        let width = texture.width() as usize;
        let height = texture.height() as usize;
        let mut pixels = vec![0; width * height * 4];
        texture.download(&mut pixels, width * 4);
        pixels[..4].try_into().unwrap()
    }
    pub fn new(image: wordcraft_gnome::PageImage, width: i32, height: i32) -> PagePaintable {
        let paintable: PagePaintable = glib::Object::new();
        let pixels = (image.width, image.height);
        let shown = (width.max(1) as u32, height.max(1) as u32);
        let density = pixels.0.div_ceil(shown.0).max(1);
        let image = filled(image, shown.0 * density, shown.1 * density);
        paintable.imp().data.replace(Raster {
            tiles: textures(image, TILE),
            patches: Vec::new(),
            pixels,
            shown: (width, height),
            density,
        });
        paintable
    }
    impl PagePaintable {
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
                    .retain(|(t, top)| *top < first || top + t.height() as u32 > end);
                let height = image.height;
                data.patches.extend(
                    textures(image, height)
                        .into_iter()
                        .map(|(texture, _)| (texture, first)),
                );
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
