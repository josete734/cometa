//! Guardia de traducciones: todo texto que ve el piloto existe en los 7 idiomas.

use std::collections::{HashMap, HashSet};

const UI: &str = include_str!("../assets/i18n/ui.tsv");

fn rows() -> HashMap<&'static str, Vec<&'static str>> {
    UI.lines()
        .skip(1)
        .filter_map(|line| {
            let cols: Vec<&'static str> = line.split('\t').collect();
            (cols.len() == 7).then(|| (cols[0], cols))
        })
        .collect()
}

/// The files of a folder of the repository, with their name.
fn sources(folder: &str, kinds: &[&str]) -> Vec<(String, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut stack = vec![root.join(folder)];
    let mut out = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if kinds
                .iter()
                .any(|kind| path.extension() == Some(kind.as_ref()))
            {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                // Git writes CRLF on Windows.
                let text = std::fs::read_to_string(&path).unwrap();
                out.push((name, text.replace("\r\n", "\n")));
            }
        }
    }
    out
}

fn without_tests(source: &str) -> &str {
    source.split("#[cfg(test)]\nmod ").next().unwrap_or(source)
}

#[test]
fn every_row_has_the_seven_languages() {
    for (line, row) in UI.lines().enumerate() {
        let filled = row.split('\t').filter(|cell| !cell.is_empty()).count();
        assert_eq!(filled, 7, "línea {}: {row:?}", line + 1);
    }
}

/// A cell left in another language shows in its letters.
#[test]
fn russian_and_chinese_use_their_own_letters() {
    // Keys and names that people of those countries read like this.
    let names = [
        "API MSP",
        "Inicio",
        "Intro",
        "Mayús",
        "Meteor75, Acro",
        "Meteor75, Angle",
        "NaN builders",
        "RTK fijo",
        "RTK flotante",
    ];
    let has = |cell: &str, from: char, to: char| cell.chars().any(|c| (from..=to).contains(&c));
    let odd: Vec<&str> = rows()
        .values()
        .filter(|row| {
            let russian = row[4] == row[0] || has(row[4], 'Ѐ', 'ӿ');
            let chinese = row[6] == row[0] || has(row[6], '一', '\u{9fff}');
            !(russian && chinese)
        })
        .map(|row| row[0])
        .filter(|key| !names.contains(key))
        .collect();
    assert!(odd.is_empty(), "sin traducir al ruso o al chino: {odd:#?}");
}

/// Texts of a source as the catalogue writes them: `~` for each value.
fn texts_of(source: &str) -> impl Iterator<Item = String> + '_ {
    let mut lines = source.split("\\\n");
    let mut whole = lines.next().unwrap_or_default().to_string();
    for line in lines {
        whole.push_str(line.trim_start());
    }
    // A quote inside a text is escaped, so any other one starts or ends a text.
    let whole = whole.replace("\\\"", "\u{1}").replace("\\'", "\u{2}");
    let pieces: Vec<String> = whole
        .split(['"', '\'', '`'])
        .map(|piece| {
            let text = piece.replace('\u{1}', "\"").replace('\u{2}', "'");
            text.replace("\\n", "\n")
        })
        .collect();
    pieces.into_iter().flat_map(|text| {
        let whole = format_template(&text);
        let lines = whole.split('\n').flat_map(|line| line.split(" · "));
        let mut out: Vec<String> = lines.map(str::to_string).collect();
        out.extend([whole.trim_start_matches('~').to_string(), text]);
        out
    })
}

/// A row that no text asks for is a burden in seven languages.
#[test]
fn every_row_is_used() {
    let mut used = HashSet::new();
    for (folder, kinds) in [
        ("crates/cometa/src", &["rs"][..]),
        ("crates/core/src", &["rs"]),
        ("ui/src", &["ts", "tsx"]),
        ("models", &["json"]),
    ] {
        for (_, source) in sources(folder, kinds) {
            used.extend(texts_of(without_tests(&source)));
        }
    }
    // The models name what they find in English: that is the second cell.
    let mut dead: Vec<&str> = rows()
        .values()
        .filter(|row| !used.contains(row[0]) && !used.contains(row[1]))
        .map(|row| row[0])
        .collect();
    dead.sort_unstable();
    assert!(dead.is_empty(), "filas que nadie usa en ui.tsv: {dead:#?}");
}

#[test]
fn bench_diagnostic_sentences_have_translations() {
    // The bench sends whole explanations and instructions to the UI via
    // text(why). They are not literal t() calls in the application.
    let catalogue = rows();
    let mut missing = Vec::new();
    for (name, source) in sources("crates/core/src/bench", &["rs"]) {
        if !matches!(
            name.as_str(),
            "checks.rs" | "axes.rs" | "blackbox.rs" | "failsafe.rs" | "firmware.rs" | "radio.rs"
        ) {
            continue;
        }
        for (i, line) in without_tests(&source).lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for sentence in line.split('"').skip(1).step_by(2) {
                if sentence.ends_with(['.', '?', '!'])
                    && sentence.contains(' ')
                    && !sentence.contains('{')
                    && !catalogue.contains_key(sentence)
                {
                    missing.push(format!("{name}:{} {sentence}", i + 1));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "Missing USB bench translations: {missing:#?}"
    );
}

#[test]
fn every_literal_t_call_in_cometa_src_exists_in_ui_tsv() {
    let map = rows();
    let mut missing = Vec::new();
    for (file, text) in sources("crates/cometa/src", &["rs"]) {
        let prod = without_tests(&text);
        let bytes = prod.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            // Busca llamadas literales `t("...")` y `fill("...")`.
            let open = [&b"t(\""[..], b"fill(\""]
                .into_iter()
                .find(|open| bytes[i..].starts_with(open))
                .filter(|_| {
                    i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
                });
            let Some(open) = open else {
                i += 1;
                continue;
            };
            let start = i + open.len();
            let mut j = start;
            while j < bytes.len() && bytes[j] != b'"' {
                j += if bytes[j] == b'\\' { 2 } else { 1 };
            }
            if j >= bytes.len() {
                break;
            }
            let lit = &prod[start..j];
            if !lit.contains('\\') && !map.contains_key(lit) {
                let line = prod[..i].bytes().filter(|&b| b == b'\n').count() + 1;
                missing.push(format!("{file}:{line}: {lit:?}"));
            }
            i = j + 1;
        }
    }
    assert!(
        missing.is_empty(),
        "cadenas pasadas a t(\"...\") sin fila en ui.tsv:\n{}",
        missing.join("\n")
    );
}

fn call_span(src: &str, from: usize) -> &str {
    let bytes = src.as_bytes();
    let mut i = from;
    let mut depth = 1usize;
    let mut in_str = false;
    let mut escape = false;
    while i < bytes.len() && depth > 0 {
        let c = bytes[i] as char;
        if in_str {
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
        } else if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
        }
        i += 1;
    }
    &src[from..i]
}

fn string_literals(src: &str) -> Vec<String> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'"' {
            i += 1;
            continue;
        }
        i += 1;
        let start = i;
        let mut escaped = false;
        while i < bytes.len() {
            let c = bytes[i] as char;
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                break;
            }
            i += 1;
        }
        if i < bytes.len() {
            out.push(src[start..i].to_string());
            i += 1;
        }
    }
    out
}

fn format_template(lit: &str) -> String {
    let mut out = String::new();
    let mut chars = lit.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                out.push('{');
                continue;
            }
            let mut depth = 1;
            for next in chars.by_ref() {
                if next == '{' {
                    depth += 1;
                } else if next == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            out.push('~');
        } else if c == '}' && chars.peek() == Some(&'}') {
            chars.next();
            out.push('}');
        } else {
            out.push(c);
        }
    }
    out
}

/// A notice is "title · detail": each part has its own row, or the whole has one.
#[test]
fn every_notice_exists_in_ui_tsv() {
    let map = rows();
    let has_row = |text: &str| {
        map.contains_key(text)
            || text
                .split(" · ")
                .all(|part| !part.contains(char::is_alphabetic) || map.contains_key(part))
    };
    let mut missing = Vec::new();
    for (file, text) in sources("crates/cometa/src", &["rs"]) {
        let prod = without_tests(&text);
        for (at, _) in prod.match_indices(".toast(") {
            let span = call_span(prod, at + ".toast(".len());
            let line = prod[..at].bytes().filter(|&b| b == b'\n').count() + 1;
            for lit in string_literals(span) {
                let words = lit.chars().filter(|c| c.is_alphabetic()).count();
                if words > 2 && !lit.contains('\\') && !has_row(&format_template(&lit)) {
                    missing.push(format!("{file}:{line}: {lit:?}"));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "avisos sin fila en ui.tsv:\n{}",
        missing.join("\n")
    );
}

fn parse_quoted(src: &str, start: usize) -> Option<(String, usize)> {
    let quote = src[start..].chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for (offset, c) in src[start + quote.len_utf8()..].char_indices() {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return Some((out, start + quote.len_utf8() + offset + c.len_utf8()));
        } else {
            out.push(c);
        }
    }
    None
}

fn plural_keys(src: &str) -> Vec<String> {
    let mut keys = Vec::new();
    let mut rest = src;
    let mut base = 0usize;
    while let Some(hit) = rest.find("plural(") {
        let abs = base + hit;
        if abs > 0
            && src[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        {
            base = abs + 7;
            rest = &src[base..];
            continue;
        }
        let mut i = abs + 7;
        let mut depth = 0usize;
        let mut quote: Option<char> = None;
        let mut esc = false;
        let mut commas = Vec::new();
        while i < src.len() {
            let c = src[i..].chars().next().unwrap();
            if let Some(q) = quote {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == q {
                    quote = None;
                }
            } else if c == '\'' || c == '"' {
                quote = Some(c);
            } else if matches!(c, '(' | '[' | '{') {
                depth += 1;
            } else if matches!(c, ')' | ']' | '}') {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if c == ',' && depth == 0 {
                commas.push(i + c.len_utf8());
            }
            i += c.len_utf8();
        }
        let mut spans = Vec::new();
        let mut from = abs + 7;
        for comma in &commas {
            spans.push((from, *comma - 1));
            from = *comma;
        }
        spans.push((from, i));
        for (a, b) in spans.into_iter().skip(1).take(2) {
            let raw = src[a..b].trim();
            if raw.starts_with('\'') || raw.starts_with('"') {
                if let Some((key, _)) = parse_quoted(raw, 0) {
                    keys.push(key);
                }
            }
        }
        base = i;
        rest = &src[base..];
    }
    keys
}

fn panel_en_keys(src: &str) -> HashSet<String> {
    let mut keys = HashSet::new();
    let Some(at) = src.find("const EN = {") else {
        return keys;
    };
    let body = &src[at + "const EN = {".len()..];
    for line in body.lines() {
        let line = line.trim();
        if line == "};" {
            break;
        }
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        let Some((key, _)) = parse_quoted(line, 0) else {
            continue;
        };
        keys.insert(key);
    }
    keys
}

fn scan_panel_js(src: &str, file: &str, problems: &mut Vec<String>) {
    let mut rest = src;
    let mut offset = 0usize;
    while let Some(hit) = rest.find("L(") {
        let abs = offset + hit;
        if abs > 0
            && src[..abs]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
        {
            offset = abs + 2;
            rest = &src[offset..];
            continue;
        }
        let mut i = abs + 2;
        while src[i..].starts_with(' ') {
            i += 1;
        }
        let quote = src.as_bytes().get(i).copied().unwrap_or(0);
        if quote == b'\'' || quote == b'"' {
            match parse_quoted(src, i) {
                Some((key, _)) => {
                    if key.contains("${") {
                        let line = src[..abs].bytes().filter(|&b| b == b'\n').count() + 1;
                        problems.push(format!("{file}:{line}: template key {key:?}"));
                    }
                }
                None => {
                    let line = src[..abs].bytes().filter(|&b| b == b'\n').count() + 1;
                    problems.push(format!("{file}:{line}: unclosed string in L()"));
                }
            }
        }
        offset = abs + 2;
        rest = &src[offset..];
    }
}

#[test]
fn web_panel_english_catalogue_covers_every_string() {
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/web");
    let i18n = std::fs::read_to_string(web.join("i18n.js")).expect("i18n.js");
    let keys = panel_en_keys(&i18n);
    assert!(keys.len() > 400, "EN dictionary too small: {}", keys.len());

    let mut used = HashSet::new();
    let mut problems = Vec::new();
    for file in [
        "crates/cometa/assets/web/app.js",
        "cloud/app/static/device.js",
    ] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        let path = if file.starts_with("crates/") {
            web.join("app.js")
        } else {
            root.join(file)
        };
        let src = std::fs::read_to_string(&path).expect("js file");
        let mut rest = src.as_str();
        let mut base = 0usize;
        let mut scan_problems = Vec::new();
        scan_panel_js(&src, file, &mut scan_problems);
        while let Some(hit) = rest.find("L(") {
            let abs = base + hit;
            if abs > 0
                && src[..abs]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                base = abs + 2;
                rest = &src[base..];
                continue;
            }
            let mut i = abs + 2;
            while src[i..].starts_with(' ') {
                i += 1;
            }
            if let Some((key, end)) = parse_quoted(&src, i) {
                used.insert(key);
                base = end;
                rest = &src[base..];
            } else {
                base = abs + 2;
                rest = &src[base..];
            }
        }
        for key in plural_keys(&src) {
            used.insert(key);
        }
        problems.extend(scan_problems);
    }
    for key in &used {
        if !keys.contains(key) {
            problems.push(format!("missing EN key: {key}"));
        }
    }
    assert!(
        problems.is_empty(),
        "panel i18n coverage problems:\n{}",
        problems.join("\n")
    );
}

#[test]
fn web_panel_video_errors_name_the_codec_cause() {
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/web");
    let js = std::fs::read_to_string(web.join("app.js")).expect("app.js");
    // Chrome cannot open old MPEG-4 Part 2 files: MediaError 4 must not read as a generic failure.
    assert!(js.contains("function videoFailText(v)") && js.contains("v.error.code === 4"));
    assert_eq!(
        js.matches("L('No se pudo cargar el vídeo.')").count(),
        1,
        "video error handlers must go through videoFailText"
    );
}
