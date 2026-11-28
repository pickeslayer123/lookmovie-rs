// cache/mod.rs
// In-memory poster image cache.
// Keys are the media slug string.
// Textures are egui TextureHandle values — they're reference-counted inside egui
// so cloning is cheap.

use egui::TextureHandle;
use std::collections::HashMap;

#[derive(Default)]
pub struct PosterCache {
    textures: HashMap<String, TextureHandle>,
    /// Slugs currently being fetched so we don't double-request.
    pending: std::collections::HashSet<String>,
}

impl PosterCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the cached texture for a slug, if ready.
    pub fn get(&self, slug: &str) -> Option<&TextureHandle> {
        self.textures.get(slug)
    }

    /// True if a fetch is already in flight for this slug.
    pub fn is_pending(&self, slug: &str) -> bool {
        self.pending.contains(slug)
    }

    /// Mark a slug as in-flight.
    pub fn mark_pending(&mut self, slug: &str) {
        self.pending.insert(slug.to_owned());
    }

    /// Clear the in-flight marker after a failed fetch.
    pub fn clear_pending(&mut self, slug: &str) {
        self.pending.remove(slug);
    }

    /// Upload raw image bytes into an egui texture and store it.
    /// Call this from the UI thread when AppMsg::PosterReady arrives.
    pub fn insert_bytes(&mut self, ctx: &egui::Context, slug: &str, bytes: &[u8]) {
        self.pending.remove(slug);

        // Decode image bytes.
        let Ok(img) = image::load_from_memory(bytes) else {
            return;
        };
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();

        let color_image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);

        let handle = ctx.load_texture(slug, color_image, egui::TextureOptions::LINEAR);

        self.textures.insert(slug.to_owned(), handle);
    }
}
