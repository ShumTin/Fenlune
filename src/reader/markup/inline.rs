use std::ops::Range;

use cpui::Align;
use html5gum::{DefaultEmitter, Token, Tokenizer};

use super::{Format, Picture, Run, Sources, Style};

// 已通过标签白名单的行内标记。预览和 HTML 导出共用整组配对结果。
pub(in crate::reader) enum Mark {
    Open(String, Format),
    Close(String),
    Break,
    Image(Box<Picture>),
    Hidden,
}

pub(in crate::reader) fn parse(
    source: &str,
    spans: impl Iterator<Item = Range<usize>>,
) -> Option<Vec<Mark>> {
    let mut stack = Vec::new();
    let mut result = Vec::new();
    let mut format = Format::default();
    let mut sources: Option<Sources> = None;
    for span in spans {
        let raw = source.get(span.clone())?;
        let mut tokens = Tokenizer::new_with_emitter(raw, DefaultEmitter::<usize>::new_with_span());
        let mark = match tokens.next()?.ok()? {
            Token::StartTag(tag) => match tag.name.as_slice() {
                b"br" => Mark::Break,
                b"img" => Mark::Image(Box::new(format.picture(
                    &tag,
                    span,
                    sources.take().unwrap_or_default(),
                    Align::Start,
                )?)),
                b"source" => {
                    sources.as_mut()?.add(&tag);
                    Mark::Hidden
                }
                _ if !tag.self_closing && stack.len() < 64 => {
                    let name = std::str::from_utf8(&tag.name).ok()?.to_owned();
                    stack.push((name.clone(), format.clone()));
                    if name == "picture" && sources.is_none() {
                        sources = Some(Sources::default());
                        Mark::Hidden
                    } else {
                        format.open(&tag)?;
                        Mark::Open(name, format.clone())
                    }
                }
                _ => return None,
            },
            Token::EndTag(tag) => {
                let (name, previous) = stack.pop()?;
                if tag.name.as_slice() != name.as_bytes() {
                    return None;
                }
                format = previous;
                if name == "picture" {
                    sources = None;
                    Mark::Hidden
                } else {
                    Mark::Close(name)
                }
            }
            _ => return None,
        };
        if tokens.next().is_some() {
            return None;
        }
        result.push(mark);
    }
    stack.is_empty().then_some(result)
}

pub(in crate::reader) fn decorate(source: &str, runs: &mut Vec<Run>, pictures: &mut Vec<Picture>) {
    let spans = runs
        .iter()
        .filter(|r| r.style == Style::Raw)
        .map(|r| r.span.clone());
    let Some(marks) = parse(source, spans) else {
        return;
    };
    let mut marks = marks.into_iter();
    let mut stack = Vec::new();
    runs.retain_mut(|run| {
        if run.style == Style::Raw {
            match marks.next() {
                Some(Mark::Open(_, format)) => stack.push(format),
                Some(Mark::Close(_)) => {
                    stack.pop();
                }
                Some(Mark::Break) => {
                    run.text = "\n".into();
                    run.style = Style::Plain;
                    return true;
                }
                Some(Mark::Image(mut image)) => {
                    if let Some(html) = &mut image.html
                        && html.link.is_none()
                    {
                        html.link = run.target.clone();
                    }
                    pictures.push(*image);
                }
                Some(Mark::Hidden) => {}
                None => return true,
            }
            return false;
        }
        if let Some(format) = stack.last() {
            format.apply(run);
        }
        true
    });
    pictures.sort_unstable_by_key(|p| p.span.start);
}
