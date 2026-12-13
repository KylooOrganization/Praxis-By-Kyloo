//! Markdown → documento ProseMirror, con los nodos y marcas que declara el editor
//! (`web/src/editor-schema`). Lo que salga de aquí tiene que ser válido para ese esquema: el editor
//! no corrige un documento mal formado.

use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use serde_json::{json, Value};

enum Kind {
    Doc,
    Paragraph,
    Heading(usize),
    Quote(Option<&'static str>),
    Code(String),
    List(Option<u64>),
    Item(Option<bool>),
    Table,
    Row {
        header: bool,
    },
    Cell,
    Image {
        src: String,
        title: String,
    },
    /// Contenedores sin nodo propio: su contenido pasa al padre.
    Transparent,
}

struct Frame {
    kind: Kind,
    children: Vec<Value>,
}

pub fn markdown_to_doc(md: &str) -> Value {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_GFM;
    let mut stack = vec![Frame {
        kind: Kind::Doc,
        children: vec![],
    }];
    let mut marks: Vec<Value> = vec![];

    for event in Parser::new_ext(md, options) {
        match event {
            Event::Start(tag) => {
                let kind = match tag {
                    Tag::Emphasis => {
                        marks.push(json!({ "type": "italic" }));
                        continue;
                    }
                    Tag::Strong => {
                        marks.push(json!({ "type": "bold" }));
                        continue;
                    }
                    Tag::Strikethrough => {
                        marks.push(json!({ "type": "strike" }));
                        continue;
                    }
                    Tag::Link { dest_url, .. } => {
                        marks.push(json!({ "type": "link", "attrs": { "href": &*dest_url } }));
                        continue;
                    }
                    Tag::Paragraph => Kind::Paragraph,
                    // El editor solo admite tres niveles de título.
                    Tag::Heading { level, .. } => Kind::Heading((level as usize).min(3)),
                    Tag::BlockQuote(kind) => Kind::Quote(kind.map(callout_variant)),
                    Tag::CodeBlock(CodeBlockKind::Fenced(info)) => Kind::Code(
                        info.split_whitespace()
                            .next()
                            .unwrap_or_default()
                            .to_string(),
                    ),
                    Tag::CodeBlock(CodeBlockKind::Indented) => Kind::Code(String::new()),
                    Tag::List(start) => Kind::List(start),
                    Tag::Item => Kind::Item(None),
                    Tag::Table(_) => Kind::Table,
                    Tag::TableHead => Kind::Row { header: true },
                    Tag::TableRow => Kind::Row { header: false },
                    Tag::TableCell => Kind::Cell,
                    Tag::Image {
                        dest_url, title, ..
                    } => Kind::Image {
                        src: dest_url.to_string(),
                        title: title.to_string(),
                    },
                    _ => Kind::Transparent,
                };
                stack.push(Frame {
                    kind,
                    children: vec![],
                });
            }
            Event::End(
                TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link,
            ) => {
                marks.pop();
            }
            Event::End(_) => close(&mut stack),
            Event::Text(text) | Event::Html(text) | Event::InlineHtml(text) => {
                push_text(&mut stack, &text, &marks)
            }
            // La marca de código excluye a todas las demás en el editor.
            Event::Code(text) => push_text(&mut stack, &text, &[json!({ "type": "code" })]),
            Event::SoftBreak => push_text(&mut stack, " ", &marks),
            Event::HardBreak => push(&mut stack, json!({ "type": "hardBreak" })),
            Event::Rule => push(&mut stack, json!({ "type": "horizontalRule" })),
            Event::TaskListMarker(done) => {
                let item = stack.iter_mut().rev().find_map(|f| match &mut f.kind {
                    Kind::Item(checked) => Some(checked),
                    _ => None,
                });
                if let Some(checked) = item {
                    *checked = Some(done);
                }
            }
            _ => {}
        }
    }

    let root = stack.pop().map(|f| f.children).unwrap_or_default();
    json!({ "type": "doc", "content": blocks(root) })
}

fn callout_variant(kind: BlockQuoteKind) -> &'static str {
    match kind {
        BlockQuoteKind::Note => "note",
        BlockQuoteKind::Tip => "tip",
        BlockQuoteKind::Important => "important",
        BlockQuoteKind::Warning => "warning",
        BlockQuoteKind::Caution => "caution",
    }
}

fn push(stack: &mut [Frame], node: Value) {
    if let Some(frame) = stack.last_mut() {
        frame.children.push(node);
    }
}

/// Añade texto y lo une con el anterior si comparten marcas: el parser lo entrega en trozos.
fn push_text(stack: &mut [Frame], text: &str, marks: &[Value]) {
    let Some(frame) = stack.last_mut() else {
        return;
    };
    if text.is_empty() {
        return;
    }
    let mut node = json!({ "type": "text", "text": text });
    if !marks.is_empty() {
        node["marks"] = Value::Array(marks.to_vec());
    }
    if let Some(last) = frame.children.last_mut() {
        if last["type"] == "text" && last.get("marks") == node.get("marks") {
            let joined = format!("{}{text}", last["text"].as_str().unwrap_or_default());
            last["text"] = Value::String(joined);
            return;
        }
    }
    frame.children.push(node);
}

/// `==texto==` es la marca de resaltado del editor y CommonMark no la conoce.
fn highlight(nodes: Vec<Value>) -> Vec<Value> {
    let mut out = vec![];
    for node in nodes {
        let is_code = node["marks"][0]["type"] == "code";
        let Some(text) = node["text"].as_str().filter(|_| !is_code) else {
            out.push(node);
            continue;
        };
        let parts: Vec<&str> = text.split("==").collect();
        // Las partes impares van resaltadas; si algo no cuadra, es un `==` literal.
        let paired = parts.len() >= 3
            && parts.len() % 2 == 1
            && parts
                .iter()
                .skip(1)
                .step_by(2)
                .all(|p| !p.is_empty() && p.trim() == *p);
        if !paired {
            out.push(node);
            continue;
        }
        for (i, part) in parts.iter().enumerate().filter(|(_, p)| !p.is_empty()) {
            let mut piece = node.clone();
            piece["text"] = json!(part);
            if i % 2 == 1 {
                let mut marks = node["marks"].as_array().cloned().unwrap_or_default();
                marks.push(json!({ "type": "highlight" }));
                piece["marks"] = Value::Array(marks);
            }
            out.push(piece);
        }
    }
    out
}

fn is_inline(node: &Value) -> bool {
    matches!(node["type"].as_str(), Some("text" | "hardBreak"))
}

fn paragraph(inline: Vec<Value>) -> Value {
    if inline.is_empty() {
        return json!({ "type": "paragraph" });
    }
    let inline = highlight(inline);
    // `[card](url)` o `[embed](url)` solos en su párrafo son una tarjeta de enlace.
    if let [only] = inline.as_slice() {
        if let (Some(label @ ("card" | "embed")), Some("link")) =
            (only["text"].as_str(), only["marks"][0]["type"].as_str())
        {
            let url = only["marks"][0]["attrs"]["href"].clone();
            return json!({ "type": "linkCard", "attrs": { "url": url, "display": label } });
        }
    }
    json!({ "type": "paragraph", "content": inline })
}

/// Envuelve en párrafos lo que venga suelto (listas apretadas, celdas) y deja los bloques.
fn blocks(children: Vec<Value>) -> Vec<Value> {
    let mut out = vec![];
    let mut inline = vec![];
    for child in children {
        if is_inline(&child) {
            inline.push(child);
        } else {
            if !inline.is_empty() {
                out.push(paragraph(std::mem::take(&mut inline)));
            }
            out.push(child);
        }
    }
    if !inline.is_empty() {
        out.push(paragraph(inline));
    }
    if out.is_empty() {
        out.push(json!({ "type": "paragraph" }));
    }
    out
}

/// Los elementos de lista y de casilla empiezan siempre por un párrafo.
fn item_content(children: Vec<Value>) -> Vec<Value> {
    let mut content = blocks(children);
    if content[0]["type"] != "paragraph" {
        content.insert(0, json!({ "type": "paragraph" }));
    }
    content
}

/// Una lista del editor es de casillas o no lo es: si vienen mezcladas, se parte.
fn lists(start: Option<u64>, items: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for (number, item) in (start.unwrap_or(1)..).zip(items) {
        let kind = match (item["type"].as_str(), start) {
            (Some("taskItem"), _) => "taskList",
            (_, Some(_)) => "orderedList",
            _ => "bulletList",
        };
        match out.last_mut().filter(|l| l["type"] == kind) {
            Some(list) => {
                if let Some(content) = list["content"].as_array_mut() {
                    content.push(item);
                }
            }
            None => {
                let mut list = json!({ "type": kind, "content": [item] });
                if kind == "orderedList" {
                    list["attrs"] = json!({ "start": number });
                }
                out.push(list);
            }
        }
    }
    out
}

fn close(stack: &mut Vec<Frame>) {
    if stack.len() < 2 {
        return;
    }
    let Some(Frame { kind, children }) = stack.pop() else {
        return;
    };
    let nodes = match kind {
        Kind::Doc | Kind::Transparent => children,
        // Las imágenes son bloques: parten el párrafo que las contenía.
        Kind::Paragraph => blocks(children),
        Kind::Heading(level) => {
            let (inline, rest): (Vec<Value>, Vec<Value>) =
                children.into_iter().partition(is_inline);
            let mut heading = json!({ "type": "heading", "attrs": { "level": level } });
            if !inline.is_empty() {
                heading["content"] = Value::Array(highlight(inline));
            }
            std::iter::once(heading).chain(rest).collect()
        }
        Kind::Quote(None) => vec![json!({ "type": "blockquote", "content": blocks(children) })],
        Kind::Quote(Some(variant)) => vec![
            json!({ "type": "callout", "attrs": { "variant": variant }, "content": blocks(children) }),
        ],
        Kind::Code(language) => {
            let text: String = children.iter().filter_map(|c| c["text"].as_str()).collect();
            let text = text.strip_suffix('\n').unwrap_or(&text);
            let mut node = json!({ "type": "codeBlock" });
            if !language.is_empty() {
                node["attrs"] = json!({ "language": language });
            }
            if !text.is_empty() {
                node["content"] = json!([{ "type": "text", "text": text }]);
            }
            vec![node]
        }
        Kind::List(start) => lists(start, children),
        Kind::Item(None) => {
            vec![json!({ "type": "listItem", "content": item_content(children) })]
        }
        Kind::Item(Some(checked)) => vec![
            json!({ "type": "taskItem", "attrs": { "checked": checked }, "content": item_content(children) }),
        ],
        Kind::Table => vec![json!({ "type": "table", "content": children })],
        Kind::Row { header } => {
            let cell = if header { "tableHeader" } else { "tableCell" };
            let cells: Vec<Value> = children
                .into_iter()
                .map(|mut c| {
                    c["type"] = json!(cell);
                    c
                })
                .collect();
            vec![json!({ "type": "tableRow", "content": cells })]
        }
        Kind::Cell => vec![json!({ "type": "tableCell", "content": blocks(children) })],
        Kind::Image { src, title } => {
            let alt: String = children.iter().filter_map(|c| c["text"].as_str()).collect();
            let mut attrs = json!({ "src": src, "alt": alt });
            if !title.is_empty() {
                attrs["title"] = json!(title);
            }
            vec![json!({ "type": "image", "attrs": attrs })]
        }
    };
    if let Some(parent) = stack.last_mut() {
        parent.children.extend(nodes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(md: &str) -> Value {
        markdown_to_doc(md)["content"].clone()
    }

    #[test]
    fn inline_marks() {
        let p = content("**n** *c* ~~t~~ `a` ==r== [l](https://x.mx)");
        let marks: Vec<&str> = p[0]["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["marks"][0]["type"].as_str())
            .collect();
        assert_eq!(
            marks,
            ["bold", "italic", "strike", "code", "highlight", "link"]
        );
    }

    #[test]
    fn literal_equals_stay() {
        assert_eq!(content("si a == b")[0]["content"][0]["text"], "si a == b");
    }

    #[test]
    fn table_with_marks_and_empty_cell() {
        let t = content("| A | B |\n|---|---|\n| **x** | |");
        assert_eq!(t[0]["type"], "table");
        assert_eq!(t[0]["content"][0]["content"][0]["type"], "tableHeader");
        let row = &t[0]["content"][1]["content"];
        assert_eq!(row[0]["type"], "tableCell");
        assert_eq!(
            row[0]["content"][0]["content"][0]["marks"][0]["type"],
            "bold"
        );
        assert_eq!(row[1]["content"], json!([{ "type": "paragraph" }]));
    }

    #[test]
    fn nested_and_task_lists() {
        let l = content("- uno\n  - dos\n\n## t\n\n- [ ] a\n- [x] b");
        assert_eq!(l[0]["content"][0]["content"][1]["type"], "bulletList");
        assert_eq!(l[2]["type"], "taskList");
        assert_eq!(l[2]["content"][1]["attrs"]["checked"], true);
    }

    #[test]
    fn mixed_list_is_split() {
        let l = content("- [ ] a\n- b");
        assert_eq!(l[0]["type"], "taskList");
        assert_eq!(l[1]["type"], "bulletList");
    }

    #[test]
    fn blocks_of_the_editor() {
        let b = content(
            "> cita\n\n> [!TIP]\n> consejo\n\n---\n\n![d](/a.png)\n\n[card](https://x.mx)\n\n#### h\n\n```ts\nlet a;\n```",
        );
        let types: Vec<&str> = b
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["type"].as_str())
            .collect();
        assert_eq!(
            types,
            [
                "blockquote",
                "callout",
                "horizontalRule",
                "image",
                "linkCard",
                "heading",
                "codeBlock"
            ]
        );
        assert_eq!(b[5]["attrs"]["level"], 3);
    }

    #[test]
    fn empty_document() {
        assert_eq!(content(""), json!([{ "type": "paragraph" }]));
    }
}
