use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::PathBuf;

use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Name, Pdf, Rect, Ref, Str};
use skrifa::font::{Blob, name::NameId};
use skrifa::raw::TableProvider;
use skrifa::{Font, GlyphId};
use subsetter::GlyphRemapper;

const IDENTITY: SystemInfo<'static> = SystemInfo {
    registry: Str(b"Adobe"),
    ordering: Str(b"Identity"),
    supplement: 0,
};

pub(super) struct Glyph {
    pub font: Name<'static>,
    pub code: u16,
    pub width: f32,
}

#[derive(Default)]
pub(super) struct Fonts {
    pub ids: Vec<(Name<'static>, Ref)>,
    pub glyphs: HashMap<char, Glyph>,
}

impl Fonts {
    pub fn load(
        pdf: &mut Pdf,
        next: &mut Ref,
        mut needed: BTreeSet<char>,
        source: &str,
    ) -> Result<Self, String> {
        let dir = env::var_os("WINDIR")
            .map(PathBuf::from)
            .ok_or("未找到 Windows 系统目录。")?
            .join("Fonts");
        let mut fonts = Self::default();
        // 每次只读取一种字体，遇到未覆盖的字符才查找下一种。
        for file in [
            "msyh.ttc",
            "segoeui.ttf",
            "seguiemj.ttf",
            "seguisym.ttf",
            "simsun.ttc",
            "simsunb.ttf",
            "NotoSansSC-VF.ttf",
        ] {
            if needed.is_empty() {
                break;
            }
            let Ok(data) = fs::read(dir.join(file)) else {
                continue;
            };
            let data = Blob::from(data);
            let Some(font) = Font::new(data.clone(), 0) else {
                continue;
            };
            let Ok(table) = font.tables().os2() else {
                continue;
            };
            // 不嵌入限制授权、禁止子集或仅允许位图的字体。
            if table.fs_type() & 0x0302 != 0 {
                continue;
            }
            let map = font.charmap();
            let used: Vec<_> = needed
                .iter()
                .filter_map(|&c| {
                    map.map_unicode(c)
                        .filter(|g| g.to_u32() != 0)
                        .map(|g| (c, g))
                })
                .collect();
            if used.is_empty() {
                continue;
            }
            let subset = Subset::new(&font, &used, fonts.ids.len())?;
            let bytes = subsetter::subset(&data, 0, &subset.remap)
                .map_err(|e| format!("无法嵌入字体 {file}。{e}"))?;
            let id = subset.embed(pdf, next, &font, &bytes)?;
            let resource = Name(file.as_bytes());
            fonts.ids.push((resource, id));
            for (i, (ch, _)) in used.into_iter().enumerate() {
                needed.remove(&ch);
                fonts.glyphs.insert(
                    ch,
                    Glyph {
                        font: resource,
                        code: (i + 1) as u16,
                        width: subset.widths[i] / 1000.,
                    },
                );
            }
        }
        if let Some(ch) = needed.first() {
            let position = source
                .find(*ch)
                .map(|at| {
                    let line = source[..at].bytes().filter(|&b| b == b'\n').count() + 1;
                    format!("第 {line} 行，")
                })
                .unwrap_or_default();
            return Err(format!(
                "{position}本机没有可嵌入的字体来显示字符“{ch}”（U+{:04X}）。",
                *ch as u32
            ));
        }
        Ok(fonts)
    }
}

struct Subset {
    name: String,
    remap: GlyphRemapper,
    ids: Vec<u8>,
    widths: Vec<f32>,
    unicode: Vec<u8>,
}

impl Subset {
    fn new(font: &Font, used: &[(char, GlyphId)], index: usize) -> Result<Self, String> {
        // 每个嵌入子集使用文档内唯一的六位大写字母前缀。
        let prefix = format!("FENLU{}", char::from(b'A' + index as u8));
        let postscript = font
            .names()
            .get(NameId::POSTSCRIPT_NAME)
            .and_then(|names| names.english_or_first())
            .ok_or("字体没有可用的 PostScript 名称。")?;
        let mut remap = GlyphRemapper::new();
        let mut unicode = UnicodeCmap::new(
            Name(format!("{prefix}-UCS").as_bytes()),
            SystemInfo {
                ordering: Str(b"UCS"),
                ..IDENTITY
            },
        );
        let metrics = font.glyph_metrics().scaled_f32(1000.);
        let mut widths = Vec::with_capacity(used.len());
        // 编码 0 保留给缺字。同形的不同字符单独编码，复制文本时能还原原字符。
        let mut ids = vec![0, 0];
        for (i, &(ch, gid)) in used.iter().enumerate() {
            let cid = u16::try_from(i + 1).map_err(|_| "文稿内的不同字符过多。")?;
            let id = u16::try_from(gid.to_u32()).map_err(|_| "字形编号超出范围。")?;
            ids.extend(remap.remap(id).to_be_bytes());
            widths.push(metrics.h_advance(gid).round());
            unicode.pair(cid, ch);
        }
        Ok(Self {
            name: format!("{prefix}+{}", postscript.name()),
            remap,
            ids,
            widths,
            unicode: unicode.finish().into_vec(),
        })
    }

    fn embed(
        &self,
        pdf: &mut Pdf,
        next: &mut Ref,
        font: &Font,
        data: &[u8],
    ) -> Result<Ref, String> {
        let id = next.bump();
        let descendant = next.bump();
        let descriptor = next.bump();
        let program = next.bump();
        let unicode = next.bump();
        let mapping = next.bump();
        let name = Name(self.name.as_bytes());
        pdf.type0_font(id)
            .base_font(name)
            .encoding_predefined(Name(b"Identity-H"))
            .descendant_font(descendant)
            .to_unicode(unicode);
        pdf.cid_font(descendant)
            .subtype(CidFontType::Type2)
            .base_font(name)
            .system_info(IDENTITY)
            .font_descriptor(descriptor)
            .cid_to_gid_map_stream(mapping)
            .widths()
            .consecutive(1, self.widths.iter().copied());
        let metrics = font.metrics().scaled_f32(1000.);
        let bounds = metrics.bounds();
        let line = metrics.h_line().ok_or("无法读取字体行高。")?;
        pdf.font_descriptor(descriptor)
            .name(name)
            .flags(FontFlags::SYMBOLIC)
            .bbox(Rect::new(
                bounds.x_min,
                bounds.y_min,
                bounds.x_max,
                bounds.y_max,
            ))
            .ascent(line.ascender)
            .descent(line.descender)
            .cap_height(metrics.cap_height().unwrap_or(line.ascender))
            .italic_angle(0.)
            .stem_v(80.)
            .font_file2(program);
        pdf.stream(program, data)
            .pair(Name(b"Length1"), data.len() as i32);
        pdf.stream(unicode, &self.unicode);
        pdf.stream(mapping, &self.ids);
        Ok(id)
    }
}
