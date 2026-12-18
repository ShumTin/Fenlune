use std::collections::HashMap;
use std::path::{Path, PathBuf};

use miniz_oxide::deflate::compress_to_vec_zlib;
use pdf_writer::{Filter, Name, Pdf, Ref};

use crate::document::images;
use crate::file::{Control, local_reference};
use crate::reader::{Picture, Reader};

#[derive(Default)]
pub(super) struct Pictures {
    files: HashMap<PathBuf, Option<usize>>,
    pub entries: Vec<Embedded>,
}

pub(super) struct Embedded {
    pub id: Ref,
    pub size: (u32, u32),
    name: String,
}

impl Embedded {
    pub fn name(&self) -> Name<'_> {
        Name(self.name.as_bytes())
    }
}

impl Pictures {
    pub fn load(
        reader: &Reader,
        note: Option<&Path>,
        pdf: &mut Pdf,
        next: &mut Ref,
        control: &Control,
    ) -> Result<Self, String> {
        let mut pictures = Self::default();
        for picture in reader.blocks.iter().flat_map(|block| &block.pictures) {
            control.check()?;
            let Some(path) = images::resolve(note, &picture.target) else {
                continue;
            };
            if pictures.files.contains_key(&path) {
                continue;
            }
            // 每次仅解码一张图片，同一路径在整篇文档中复用一个图像对象。
            let bitmap = local_reference(&path)
                .ok()
                .filter(|ok| *ok)
                .and_then(|_| images::load(&path));
            let index = bitmap.map(|bitmap| {
                let size = bitmap.size();
                let bytes = on_white(bitmap.rgba());
                let id = next.bump();
                let mut image = pdf.image_xobject(id, &bytes);
                image.filter(Filter::FlateDecode);
                image.width(size.0 as i32).height(size.1 as i32);
                image.color_space().device_rgb();
                image.bits_per_component(8);
                let index = pictures.entries.len();
                pictures.entries.push(Embedded {
                    id,
                    size,
                    name: format!("Im{index}"),
                });
                index
            });
            pictures.files.insert(path, index);
        }
        Ok(pictures)
    }

    pub fn get(&self, note: Option<&Path>, picture: &Picture) -> Option<&Embedded> {
        let path = images::resolve(note, &picture.target)?;
        self.entries.get((*self.files.get(&path)?)?)
    }
}

// 按白色纸张合成透明像素，透明区域不会变成黑底，也无需另存一份透明度蒙版。
fn on_white(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.as_chunks::<4>().0 {
        let alpha = pixel[3] as u16;
        for &c in &pixel[..3] {
            rgb.push(((c as u16 * alpha + 255 * (255 - alpha) + 127) / 255) as u8);
        }
    }
    compress_to_vec_zlib(&rgb, 4)
}
