use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Arc;

use crate::library::normalized;
use crate::{Document, FileKey, Layer, Meaning, Outline};

/// The most pixels that are read, so that a small file can't fill the memory.
const MOST_PIXELS: u64 = 1 << 26;

/// The content of a picture file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Red, green, blue and opacity of all pixels, in rows from the top.
    pub pixels: Vec<u8>,
}

impl Picture {
    /// Reads a PNG, or nothing if it is broken or too large.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let mut decoder = png::Decoder::new(Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().ok()?;
        let (width, height) = reader.info().size();
        if u64::from(width) * u64::from(height) > MOST_PIXELS {
            return None;
        }
        let mut pixels = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut pixels).ok()?;
        pixels.truncate(info.buffer_size());
        if info.color_type == png::ColorType::GrayscaleAlpha {
            pixels = pixels.as_chunks().0.iter().flat_map(|[grey, opacity]| [*grey, *grey, *grey, *opacity]).collect();
        }
        Some(Self { width: info.width, height: info.height, pixels })
    }
}

/// What a search for a picture found.
#[derive(Clone, Debug)]
pub enum FoundPicture {
    /// The picture.
    Here(Arc<Picture>),
    /// It exists, but has to be loaded first.
    NotLoaded(FileKey),
    /// No layer has it, or it is broken.
    Missing,
}

/// The pictures that textures can refer to.
#[derive(Clone, Debug, Default)]
pub struct Pictures {
    files: BTreeMap<FileKey, Known>,
}

#[derive(Clone, Debug)]
enum Known {
    Listed,
    Loaded(Arc<Picture>),
    Broken,
}

impl Pictures {
    /// The folders of a layer in which pictures are looked up.
    const FOLDERS: [&str; 4] = ["textures/", "", "parts/textures/", "parts/"];

    pub(crate) fn list(&mut self, file: FileKey) {
        self.files.entry(file).or_insert(Known::Listed);
    }

    pub(crate) fn insert(&mut self, file: FileKey, picture: Option<Arc<Picture>>) {
        self.files.insert(file, picture.map_or(Known::Broken, Known::Loaded));
    }

    /// Whether a picture exists, but nobody has read it yet.
    pub(crate) fn is_waiting(&self, file: &FileKey) -> bool {
        matches!(self.files.get(file), Some(Known::Listed))
    }

    pub(crate) fn remove(&mut self, file: &FileKey) {
        self.files.remove(file);
    }

    pub(crate) fn clear(&mut self, layer: Layer) {
        self.files.retain(|file, _| file.layer != layer);
    }

    /// All pictures that exist, by layer and path.
    pub fn files(&self) -> impl Iterator<Item = &FileKey> {
        self.files.keys()
    }

    /// Finds the picture that a line names. A path on somebody's disk counts as the name at its end.
    pub fn find(&self, name: &str) -> FoundPicture {
        let name = normalized(name);
        let end = name.rsplit_once('/').map(|(_, end)| end);
        for name in std::iter::once(&*name).chain(end) {
            for layer in [Layer::Beside, Layer::Project, Layer::Unofficial, Layer::Official] {
                for folder in Self::FOLDERS {
                    let file = FileKey { layer, path: format!("{folder}{name}").into() };
                    match self.files.get(&file) {
                        Some(Known::Loaded(picture)) => return FoundPicture::Here(Arc::clone(picture)),
                        Some(Known::Listed) => return FoundPicture::NotLoaded(file),
                        Some(Known::Broken) => return FoundPicture::Missing,
                        None => {}
                    }
                }
            }
        }
        FoundPicture::Missing
    }

    /// The pictures that have to be loaded to show a file: those of its textures and of its background.
    pub(crate) fn wanted_by(&self, document: &Document, outline: &Outline) -> Vec<FileKey> {
        let textures = outline.textures.iter();
        let names = textures.flat_map(|texture| std::iter::once(&texture.picture).chain(&texture.gloss));
        let names = names.filter(|name| !outline.pictures.contains_key(name.as_str()));
        let backdrops = document.lines().filter_map(|line| match line.meaning() {
            Meaning::Backdrop(backdrop) => Some(&backdrop.path),
            _ => None,
        });
        let not_loaded = names.chain(backdrops).filter_map(|name| match self.find(name) {
            FoundPicture::NotLoaded(file) => Some(file),
            _ => None,
        });
        not_loaded.collect()
    }
}
