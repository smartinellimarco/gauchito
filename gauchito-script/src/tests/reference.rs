use std::collections::HashMap;

use serde_json::{Value, json};

use super::docs::{docs, pages};

struct Section {
    title: String,
    intro: String,
    items: Vec<Item>,
}

struct Item {
    kind: &'static str,
    class: String,
    name: String,
    id: String,
    prose: String,
    ty: Option<String>,
    fields: Vec<Entry>,
    params: Vec<Entry>,
    returns: Vec<Entry>,
}

struct Entry {
    name: String,
    ty: String,
    desc: String,
}

struct Block {
    prose: String,
    tags: Vec<(String, String)>,
    decl: String,
}

fn slug(title: &str) -> String {
    title.to_lowercase().replace(' ', "-")
}

fn kebab(name: &str) -> String {
    let mut out = String::new();

    for c in name.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('-');
        }

        if c == '.' || c == ':' {
            out.push('-');
        } else {
            out.push(c.to_ascii_lowercase());
        }
    }

    out
}

fn closing(text: &str, open: usize) -> usize {
    let first = text[open..].chars().next().unwrap();

    if first == '"' || first == '\'' {
        return open + 2 + text[open + 1..].find(first).unwrap();
    }

    let close = match first {
        '{' => '}',
        '(' => ')',
        _ => '>',
    };
    let mut depth = 0;

    for (at, c) in text[open..].char_indices() {
        if c == first {
            depth += 1;
        } else if c == close {
            depth -= 1;
        }

        if depth == 0 {
            return open + at + 1;
        }
    }

    panic!("unclosed {first} in {text}");
}

fn term(text: &str, from: usize) -> usize {
    let mut at = from;
    let first = text[at..].chars().next().unwrap_or(' ');

    if "{(\"'".contains(first) {
        at = closing(text, at);
    } else {
        at += text[at..].find(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_')).unwrap_or(text.len() - at);
    }

    assert!(at > from, "a type was expected at {from} of {text}");

    loop {
        if text[at..].starts_with('<') {
            at = closing(text, at);
        } else if text[at..].starts_with("[]") {
            at += 2;
        } else if text[at..].starts_with('?') {
            at += 1;
        } else {
            return at;
        }
    }
}

fn typed(text: &str) -> (&str, &str) {
    let mut at = term(text, 0);

    while let Some(rest) = text[at..].trim_start().strip_prefix('|') {
        at = term(text, text.len() - rest.trim_start().len());
    }

    (&text[..at], text[at..].trim_start())
}

fn described(rest: &str, whole: &str) -> String {
    if rest.is_empty() {
        return String::new();
    }

    rest.strip_prefix("# ").unwrap_or_else(|| panic!("a description goes after #: {whole}")).to_string()
}

fn named(text: &str) -> Entry {
    let (name, rest) = text.split_once(' ').unwrap();
    let (ty, rest) = typed(rest);

    Entry { name: name.to_string(), ty: ty.to_string(), desc: described(rest, text) }
}

fn positional(text: &str) -> Entry {
    let entry = named(text);
    let optional = if entry.name.ends_with('?') { "?" } else { "" };
    let (name, desc) = entry.desc.split_once(": ").unwrap_or((&entry.desc, ""));

    assert!(!name.is_empty() && !name.contains(' '), "a positional field names itself after #: {text}");

    Entry { name: format!("{name}{optional}"), ty: entry.ty, desc: desc.to_string() }
}

fn returned(text: &str) -> Entry {
    let (ty, rest) = typed(text);
    let (name, rest) = if rest.starts_with('#') { ("", rest) } else { rest.split_once(' ').unwrap_or((rest, "")) };

    Entry { name: name.to_string(), ty: ty.to_string(), desc: described(rest, text) }
}

fn block(chunk: &str) -> Block {
    let mut found = Block { prose: String::new(), tags: Vec::new(), decl: String::new() };

    for line in chunk.lines() {
        if let Some(tag) = line.strip_prefix("---@") {
            let (name, rest) = tag.split_once(' ').unwrap_or((tag, ""));
            found.tags.push((name.to_string(), rest.to_string()));
        } else if let Some(text) = line.strip_prefix("---") {
            found.prose.push_str(text.strip_prefix(' ').unwrap_or(text));
            found.prose.push('\n');
        } else {
            found.decl = line.to_string();
        }
    }

    found
}

fn tagged<'a>(block: &'a Block, name: &str) -> Vec<&'a str> {
    block.tags.iter().filter(|(n, _)| n == name).map(|(_, rest)| rest.as_str()).collect()
}

fn item(block: &Block) -> Option<Item> {
    let mut found = Item {
        kind: "",
        class: String::new(),
        name: String::new(),
        id: String::new(),
        prose: block.prose.clone(),
        ty: None,
        fields: Vec::new(),
        params: Vec::new(),
        returns: Vec::new(),
    };

    for (name, _) in &block.tags {
        assert!(
            ["class", "field", "alias", "param", "return", "answer", "type", "generic"].contains(&name.as_str()),
            "@{name}"
        );
    }

    if let Some(alias) = tagged(block, "alias").first() {
        let (name, ty) = alias.split_once(' ').unwrap();

        found.kind = "type";
        found.name = name.strip_prefix("gauchito.").unwrap().to_string();
        found.ty = Some(typed(ty).0.to_string());
    } else if let Some(class) = tagged(block, "class").first() {
        let fields = tagged(block, "field");

        found.kind = "type";
        found.class = class.to_string();
        found.name = class.strip_prefix("gauchito.").unwrap().to_string();

        found.returns = tagged(block, "answer").into_iter().map(returned).collect();

        for field in fields {
            if let Some(word) = field.strip_prefix("[1] ") {
                found.kind = "request";
                found.name = word.trim_matches('"').to_string();
            } else if field.starts_with('[') {
                found.params.push(positional(field));
            } else {
                found.fields.push(named(field));
            }
        }
    } else if let Some(signature) = block.decl.strip_prefix("function ") {
        let (name, _) = signature.split_once('(').unwrap();

        found.kind = "function";
        found.name = name.to_string();
        found.params = tagged(block, "param").into_iter().map(named).collect();
        found.returns = tagged(block, "return").into_iter().map(returned).collect();
    } else if let Some(ty) = tagged(block, "type").first() {
        let (name, _) = block.decl.split_once(" = ").unwrap();

        found.kind = "value";
        found.name = name.to_string();
        found.ty = Some(typed(ty).0.to_string());
    } else {
        assert!(block.prose.is_empty() || block.decl.ends_with(" = {}"), "nothing to show for {}", block.decl);

        return None;
    }

    found.id = match found.kind {
        "request" => kebab(found.class.strip_prefix("gauchito.").unwrap()),
        _ => kebab(&found.name),
    };

    Some(found)
}

fn parse(source: &str) -> Vec<Section> {
    let mut sections: Vec<Section> = Vec::new();

    for chunk in source.split("\n\n") {
        if let Some(rest) = chunk.strip_prefix("-- # ") {
            let (title, intro) = rest.split_once('\n').unwrap();
            let intro: Vec<&str> = intro.lines().map(|line| line.strip_prefix("-- ").unwrap_or("")).collect();

            sections.push(Section { title: title.to_string(), intro: intro.join("\n"), items: Vec::new() });
        } else if let Some(rest) = chunk.strip_prefix("-- ## ") {
            let (title, intro) = rest.split_once('\n').unwrap_or((rest, ""));
            let intro: Vec<&str> = intro.lines().map(|line| line.strip_prefix("-- ").unwrap_or("")).collect();
            let group = Item {
                kind: "group",
                class: String::new(),
                name: title.to_string(),
                id: slug(title),
                prose: intro.join("\n"),
                ty: None,
                fields: Vec::new(),
                params: Vec::new(),
                returns: Vec::new(),
            };

            sections.last_mut().unwrap().items.push(group);
        } else if let Some(section) = sections.last_mut() {
            section.items.extend(item(&block(chunk)));
        }
    }

    sections
}

fn links(sections: &[Section]) -> HashMap<String, String> {
    let mut found = HashMap::new();

    for section in sections {
        for item in &section.items {
            let link = format!("../{}/#{}", slug(&section.title), item.id);
            let taken = match item.kind {
                "type" => found.insert(format!("gauchito.{}", item.name), link),
                "request" => found.insert(item.class.clone(), link),
                "group" => None,
                _ => found.insert(item.name.clone(), link),
            };

            assert!(taken.is_none(), "{} is there twice", item.name);
        }
    }

    found
}

fn prose(text: &str, own: &str, links: &HashMap<String, String>) -> String {
    let mut out = String::new();

    for (i, part) in text.split("```").enumerate() {
        if i % 2 == 1 {
            out.push_str(&format!("```{part}```"));

            continue;
        }

        for (j, span) in part.split('`').enumerate() {
            let name = span.strip_suffix("()").unwrap_or(span);
            let link = links.get(name).filter(|link| !link.ends_with(&format!("#{own}")));

            match (j % 2, link) {
                (0, _) => out.push_str(span),
                (_, Some(link)) => out.push_str(&format!("[`{span}`]({link})")),
                (_, None) => out.push_str(&format!("`{span}`")),
            }
        }
    }

    out
}

fn parts(ty: &str, links: &HashMap<String, String>) -> Value {
    let mut out = Vec::new();
    let mut rest = ty;

    while let Some(at) = rest.find("gauchito.") {
        let len = rest[at..].find(|c: char| !(c.is_alphanumeric() || c == '.')).unwrap_or(rest.len() - at);
        let name = &rest[at..at + len];
        let link = links.get(name).unwrap_or_else(|| panic!("{name} is not in the reference"));

        out.push(json!({ "text": &rest[..at] }));
        out.push(json!({ "text": name.strip_prefix("gauchito.").unwrap(), "href": link }));
        rest = &rest[at + len..];
    }

    out.push(json!({ "text": rest }));

    Value::Array(out)
}

fn entries(entries: &[Entry], links: &HashMap<String, String>) -> Value {
    let mut out = Vec::new();

    for entry in entries {
        out.push(json!({ "name": entry.name, "type": parts(&entry.ty, links), "desc": prose(&entry.desc, "", links) }));
    }

    Value::Array(out)
}

fn rendered(sections: &[Section]) -> String {
    let links = links(sections);
    let mut out = serde_json::Map::new();

    for section in sections {
        let mut items = Vec::new();

        for item in &section.items {
            items.push(json!({
                "kind": item.kind,
                "name": item.name,
                "id": item.id,
                "prose": prose(&item.prose, &item.id, &links),
                "type": item.ty.as_ref().map(|ty| parts(ty, &links)),
                "fields": entries(&item.fields, &links),
                "params": entries(&item.params, &links),
                "returns": entries(&item.returns, &links),
            }));
        }

        out.insert(slug(&section.title), json!({ "intro": prose(&section.intro, "", &links), "items": items }));
    }

    serde_json::to_string_pretty(&out).unwrap() + "\n"
}

#[test]
fn the_reference_data_is_gauchito_lua_parsed() {
    let source = std::fs::read_to_string(docs().join("../../gauchito-script/lua/gauchito.lua")).unwrap();
    let sections = parse(&source);
    let path = docs().join("../static/reference.json");
    let data = rendered(&sections);

    for section in &sections {
        let page = docs().join("reference").join(slug(&section.title) + ".md");

        assert!(page.exists(), "{} has no page", section.title);
    }

    if std::fs::read_to_string(&path).ok().as_deref() != Some(data.as_str()) {
        std::fs::write(&path, data).unwrap();
        panic!("docs/static/reference.json was behind gauchito.lua and is now written: run the tests again");
    }
}

#[test]
fn every_link_into_the_reference_names_an_entry_it_has() {
    let source = std::fs::read_to_string(docs().join("../../gauchito-script/lua/gauchito.lua")).unwrap();
    let sections = parse(&source);
    let mut entries = Vec::new();

    for section in &sections {
        for item in &section.items {
            entries.push(format!("reference/{}/#{}", slug(&section.title), item.id));
        }
    }

    for page in pages(&docs()) {
        let text = std::fs::read_to_string(&page).unwrap();

        for (at, _) in text.match_indices("reference/") {
            let link = &text[at..];
            let end = link.find([')', ' ', '\n', '"']).unwrap_or(link.len());
            let link = &link[..end];

            if link.contains('#') {
                assert!(
                    entries.iter().any(|entry| entry == link),
                    "{}: {link} is not in the reference",
                    page.display()
                );
            }
        }
    }
}
