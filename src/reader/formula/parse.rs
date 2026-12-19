use winc_preview::markdown::math::{self, Node};

const INVALID: &str = "公式不完整，请检查括号和参数";
const LIMIT: &str = "公式过长或嵌套过深，已保留源码";
const UNSUPPORTED: &str = "公式中有不支持的命令或语法";

// 上游将未识别的环境也当作居中的矩阵，此处只渲染能确定结构的环境。
fn supported_environment(name: &str) -> bool {
    matches!(
        name.strip_suffix('*').unwrap_or(name),
        "matrix"
            | "pmatrix"
            | "bmatrix"
            | "Bmatrix"
            | "vmatrix"
            | "Vmatrix"
            | "smallmatrix"
            | "cases"
            | "dcases"
            | "rcases"
            | "array"
            | "subarray"
            | "aligned"
            | "align"
            | "alignat"
            | "alignedat"
            | "split"
            | "eqnarray"
            | "flalign"
            | "gather"
            | "gathered"
            | "equation"
    )
}

pub(super) fn parse(tex: &str) -> Result<Node, &'static str> {
    if tex.trim().is_empty() {
        return Err("请在定界符之间输入公式");
    }
    check_source(tex)?;
    let node = math::parse(tex);
    check_node(&node, 0)?;
    Ok(node)
}

// 上游解析器会容忍未闭合的分组和环境。即时编辑时保留这些原文，避免误显示成另一条公式。
fn check_source(mut tex: &str) -> Result<(), &'static str> {
    if tex.len() > 8192 {
        return Err(LIMIT);
    }
    let mut groups = Vec::new();
    let mut scripts = 0;
    let mut commands = 0;
    while let Some(c) = tex.chars().next() {
        tex = &tex[c.len_utf8()..];
        match c {
            '{' => groups.push("{"),
            '}' if groups.pop() != Some("{") => return Err(INVALID),
            '^' | '_' | '\'' => {
                scripts += 1;
                if scripts > 256 {
                    return Err(LIMIT);
                }
            }
            '\\' => {
                let end = tex.bytes().take_while(u8::is_ascii_alphabetic).count();
                if end == 0 {
                    let next = tex.chars().next().ok_or(INVALID)?;
                    tex = &tex[next.len_utf8()..];
                    continue;
                }
                let (name, rest) = tex.split_at(end);
                tex = rest.trim_start();
                commands += 1;
                if commands > 512 {
                    return Err(LIMIT);
                }
                match name {
                    "begin" | "end" => {
                        let (env, rest) = tex
                            .strip_prefix('{')
                            .and_then(|s| s.split_once('}'))
                            .ok_or(INVALID)?;
                        if !supported_environment(env) {
                            return Err(UNSUPPORTED);
                        }
                        if name == "begin" {
                            groups.push(env);
                        } else if groups.pop() != Some(env) {
                            return Err("公式环境的开始和结束不匹配");
                        }
                        tex = rest;
                    }
                    "left" => groups.push("\\left"),
                    "right" if groups.pop() != Some("\\left") || tex.is_empty() => {
                        return Err(INVALID);
                    }
                    "sqrt" if tex.starts_with('[') && !tex.contains(']') => return Err(INVALID),
                    _ => {}
                }
            }
            _ => {}
        }
        if groups.len() > 32 {
            return Err(LIMIT);
        }
    }
    groups.is_empty().then_some(()).ok_or(INVALID)
}

fn argument(node: &Node, depth: usize) -> Result<(), &'static str> {
    if matches!(node, Node::Row(parts) if parts.is_empty()) {
        return Err(INVALID);
    }
    check_node(node, depth)
}

fn check_node(node: &Node, depth: usize) -> Result<(), &'static str> {
    if depth > 40 {
        return Err(LIMIT);
    }
    let next = depth + 1;
    match node {
        Node::Error(_) => Err(UNSUPPORTED),
        Node::Row(parts) => parts.iter().try_for_each(|n| check_node(n, next)),
        Node::Grid(grid) => grid
            .rows
            .iter()
            .flatten()
            .try_for_each(|n| check_node(n, next)),
        Node::Frac(a, b, ..) => {
            argument(a, next)?;
            argument(b, next)
        }
        Node::Sqrt(index, body) => {
            if let Some(n) = index {
                argument(n, next)?;
            }
            argument(body, next)
        }
        Node::Scripts(base, top, bottom) | Node::Stack(base, top, bottom) => {
            check_node(base, next)?;
            for n in top.iter().chain(bottom) {
                argument(n, next)?;
            }
            Ok(())
        }
        Node::Accent(_, body) | Node::Boxed(body) | Node::Phantom(body) => argument(body, next),
        Node::Class(_, body)
        | Node::Style(_, body)
        | Node::Color(_, body)
        | Node::Fenced(_, body, _) => check_node(body, next),
        Node::Sym(..) | Node::Big(..) | Node::Op(..) | Node::Space(_) => Ok(()),
    }
}
