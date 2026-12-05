//! Notes the listener keeps.
//!
//! A note is a page of Markdown, optionally about a song, an artist, an album,
//! a playlist or a show. The pages live in the state folder, written whole
//! through `fastframe_file` like the play history, and the Markdown follows
//! what GitHub renders: headings, bold, italics, strike-through, inline code,
//! fenced code, quotes, lists, task lists, links and rules.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

/// The most pages kept. The oldest goes when a new one would pass this.
const KEPT: usize = 500;
/// How much of a page's first line the library shows.
const PREVIEW_CHARS: usize = 140;

/// One note: a page of Markdown, optionally about something in Spotify.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// The Spotify URI the note is about, when it is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// What the subject was called when the note was written, so the library
    /// can say what a page is about without asking Spotify.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub subject_name: String,
    /// Unix seconds of the last change, for showing the newest first.
    #[serde(default)]
    pub updated_at: i64,
}

impl Note {
    /// The first line of the page with its Markdown markers dropped, for the
    /// library's rows.
    pub fn preview(&self) -> String {
        let line = self
            .body
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !is_rule(line))
            .unwrap_or("");
        let line = line
            .trim_start_matches(['#', '>', '-', '*', '+', ' '])
            .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ')')
            .trim();
        let mut text: String = line.chars().take(PREVIEW_CHARS).collect();
        if line.chars().count() > PREVIEW_CHARS {
            text.push('…');
        }
        text
    }
}

/// Every note, newest first, kept in memory and written to one file.
#[derive(Default)]
pub struct Notes {
    pages: Vec<Note>,
    /// Set when the pages differ from the file.
    dirty: bool,
    /// Set by the file writer when a handed-over write failed.
    failed: Arc<AtomicBool>,
}

impl Notes {
    /// Reads the pages, or starts empty when the file is unreadable.
    pub fn load(path: &Path) -> Self {
        let pages = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Vec<Note>>(&text).ok())
            .unwrap_or_default();
        Self {
            pages,
            ..Self::default()
        }
    }

    pub fn pages(&self) -> &[Note] {
        &self.pages
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn len(&self) -> usize {
        self.pages.len()
    }

    pub fn get(&self, id: &str) -> Option<&Note> {
        self.pages.iter().find(|note| note.id == id)
    }

    /// The note about `uri`, if one was written.
    pub fn for_subject(&self, uri: &str) -> Option<&Note> {
        self.pages
            .iter()
            .find(|note| note.subject.as_deref() == Some(uri))
    }

    /// Starts a page, newest first, and answers its id. An empty title reads
    /// as "Untitled note" until the person names it.
    pub fn create(
        &mut self,
        title: String,
        subject: Option<(String, String)>,
        now: i64,
    ) -> String {
        let id = fresh_id();
        let (subject, subject_name) = match subject {
            Some((uri, name)) => (Some(uri), name),
            None => (None, String::new()),
        };
        self.pages.insert(
            0,
            Note {
                id: id.clone(),
                title,
                body: String::new(),
                subject,
                subject_name,
                updated_at: now,
            },
        );
        if self.pages.len() > KEPT {
            self.pages.truncate(KEPT);
        }
        self.dirty = true;
        id
    }

    /// Puts `note` back, replacing a page of the same id. For tests and for
    /// restoring a page that a write failed to keep.
    pub fn insert(&mut self, note: Note) {
        match self.pages.iter_mut().find(|held| held.id == note.id) {
            Some(held) => *held = note,
            None => self.pages.insert(0, note),
        }
        self.dirty = true;
    }

    /// Writes `title` and `body` over the page `id`, if anything changed.
    pub fn update(&mut self, id: &str, title: String, body: String, now: i64) -> bool {
        let Some(note) = self.pages.iter_mut().find(|note| note.id == id) else {
            return false;
        };
        if note.title == title && note.body == body {
            return false;
        }
        note.title = title;
        note.body = body;
        note.updated_at = now;
        self.dirty = true;
        true
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.pages.len();
        self.pages.retain(|note| note.id != id);
        let removed = self.pages.len() != before;
        self.dirty |= removed;
        removed
    }

    /// Whether the file may not hold the pages in memory.
    pub fn needs_save(&self) -> bool {
        self.dirty || self.failed.load(Ordering::SeqCst)
    }

    /// Hands the pages to `files` if they changed. A write that fails leaves
    /// them to be written by the next save. Notes are the person's own, so the
    /// file is readable by its owner only.
    pub fn save(&mut self, files: &fastframe_file::Writer, path: &Path) {
        let failed = self.failed.swap(false, Ordering::SeqCst);
        if !std::mem::take(&mut self.dirty) && !failed {
            return;
        }
        match serde_json::to_string(&self.pages) {
            Ok(text) => {
                let failed = self.failed.clone();
                files.write_or(path, text, fastframe_file::Access::Private, move || {
                    failed.store(true, Ordering::SeqCst)
                });
            }
            Err(error) => {
                self.dirty = true;
                log::warn!("could not write the notes: {error}");
            }
        }
    }
}

/// An id no other page has: the clock in milliseconds plus a counter for two
/// pages made within one millisecond.
fn fresh_id() -> String {
    use std::sync::atomic::AtomicU64;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let millis = jiff::Timestamp::now().as_millisecond();
    let count = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{millis}-{count}")
}

// ---- Markdown -----------------------------------------------------------------

/// One block of a page, as GitHub's renderer groups them.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading { level: u8, text: String },
    Paragraph(String),
    Bullets(Vec<ListItem>),
    Numbered(Vec<ListItem>),
    Quote(String),
    Code { language: String, text: String },
    Rule,
}

/// One list line: how far it is indented, whether it is a task, and its text.
#[derive(Clone, Debug, PartialEq)]
pub struct ListItem {
    /// Nesting, from the leading spaces, at most 4.
    pub depth: u8,
    /// `Some(true)` for `- [x]`, `Some(false)` for `- [ ]`.
    pub task: Option<bool>,
    pub text: String,
}

/// A run of text in one style, with where it leads when it is a link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// Splits a page into blocks, the way GitHub's Markdown does.
pub fn blocks(source: &str) -> Vec<Block> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    let mut list: Option<(bool, Vec<ListItem>)> = None;
    let mut index = 0;

    while index < lines.len() {
        let start = lines[index].trim();
        if start.is_empty() {
            flush_paragraph(&mut out, &mut paragraph);
            flush_list(&mut out, &mut list);
            index += 1;
            continue;
        }
        if let Some(rest) = start.strip_prefix("```") {
            flush_paragraph(&mut out, &mut paragraph);
            flush_list(&mut out, &mut list);
            let language = rest.trim().to_string();
            index += 1;
            let mut code = Vec::new();
            while index < lines.len() {
                if lines[index].trim_start().starts_with("```") {
                    index += 1;
                    break;
                }
                code.push(lines[index]);
                index += 1;
            }
            out.push(Block::Code {
                language,
                text: code.join("\n"),
            });
            continue;
        }
        if let Some((level, text)) = heading(start) {
            flush_paragraph(&mut out, &mut paragraph);
            flush_list(&mut out, &mut list);
            out.push(Block::Heading {
                level,
                text: text.to_string(),
            });
            index += 1;
            continue;
        }
        if is_rule(start) {
            flush_paragraph(&mut out, &mut paragraph);
            flush_list(&mut out, &mut list);
            out.push(Block::Rule);
            index += 1;
            continue;
        }
        if let Some(rest) = start.strip_prefix('>') {
            flush_paragraph(&mut out, &mut paragraph);
            flush_list(&mut out, &mut list);
            let mut quoted = vec![rest.trim_start().to_string()];
            index += 1;
            while index < lines.len() {
                let next = lines[index].trim_start();
                match next.strip_prefix('>') {
                    Some(rest) => {
                        quoted.push(rest.trim_start().to_string());
                        index += 1;
                    }
                    None => break,
                }
            }
            out.push(Block::Quote(quoted.join(" ")));
            continue;
        }
        if let Some(line) = list_line(lines[index]) {
            flush_paragraph(&mut out, &mut paragraph);
            let numbered = line.numbered;
            match list.take() {
                Some((kind, mut items)) if kind == numbered => {
                    items.push(line.item);
                    list = Some((numbered, items));
                }
                Some((kind, items)) => {
                    out.push(if kind {
                        Block::Numbered(items)
                    } else {
                        Block::Bullets(items)
                    });
                    list = Some((numbered, vec![line.item]));
                }
                None => list = Some((numbered, vec![line.item])),
            }
            index += 1;
            continue;
        }
        flush_list(&mut out, &mut list);
        paragraph.push(start);
        index += 1;
    }
    flush_paragraph(&mut out, &mut paragraph);
    flush_list(&mut out, &mut list);
    out
}

fn flush_paragraph(out: &mut Vec<Block>, paragraph: &mut Vec<&str>) {
    if paragraph.is_empty() {
        return;
    }
    let text = paragraph.join(" ").trim().to_string();
    paragraph.clear();
    if !text.is_empty() {
        out.push(Block::Paragraph(text));
    }
}

fn flush_list(out: &mut Vec<Block>, list: &mut Option<(bool, Vec<ListItem>)>) {
    let Some((numbered, items)) = list.take() else {
        return;
    };
    if items.is_empty() {
        return;
    }
    out.push(if numbered {
        Block::Numbered(items)
    } else {
        Block::Bullets(items)
    });
}

/// `#` to `######`, then the rest of the line.
fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &line[hashes..];
    if rest.is_empty() {
        return Some((hashes as u8, ""));
    }
    let text = rest.strip_prefix(' ')?;
    Some((hashes as u8, text.trim_end()))
}

/// Three or more `-`, `*` or `_`, and nothing else.
pub fn is_rule(line: &str) -> bool {
    let line = line.trim();
    let mut chars = line.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !matches!(first, '-' | '*' | '_') {
        return false;
    }
    let count = line.chars().count();
    count >= 3 && line.chars().all(|c| c == first)
}

struct ListLine {
    numbered: bool,
    item: ListItem,
}

/// A bullet or a numbered line, with its nesting and task box.
fn list_line(line: &str) -> Option<ListLine> {
    let indent = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
    let depth = (indent / 2).min(4) as u8;
    let rest = line[indent..].trim_start();
    let (numbered, rest) = if let Some(rest) = rest
        .strip_prefix("- ")
        .or_else(|| rest.strip_prefix("* "))
        .or_else(|| rest.strip_prefix("+ "))
    {
        (false, rest)
    } else {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let after_digits = &rest[digits..];
        let rest = after_digits
            .strip_prefix(". ")
            .or_else(|| after_digits.strip_prefix(") "))?;
        (true, rest)
    };
    let (task, text) = if let Some(text) = rest.strip_prefix("[ ] ") {
        (Some(false), text)
    } else if let Some(text) = rest
        .strip_prefix("[x] ")
        .or_else(|| rest.strip_prefix("[X] "))
    {
        (Some(true), text)
    } else {
        (None, rest)
    };
    Some(ListLine {
        numbered,
        item: ListItem {
            depth,
            task,
            text: text.trim_end().to_string(),
        },
    })
}

/// Splits inline Markdown into runs of styled text.
pub fn spans(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    collect(&chars, &mut out, Span::default());
    out
}

fn collect(chars: &[char], out: &mut Vec<Span>, base: Span) {
    let mut current = base.clone();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        match c {
            '\\' if index + 1 < chars.len() => {
                current.text.push(chars[index + 1]);
                index += 2;
                continue;
            }
            '`' => {
                if let Some(end) = (index + 1..chars.len()).find(|&at| chars[at] == '`') {
                    flush(out, &mut current);
                    let mut span = base.clone();
                    span.text = chars[index + 1..end].iter().collect();
                    span.code = true;
                    out.push(span);
                    index = end + 1;
                    continue;
                }
            }
            '[' => {
                if let Some((label, url, next)) = link(chars, index) {
                    flush(out, &mut current);
                    let mut span = base.clone();
                    span.text = label;
                    span.link = Some(url);
                    out.push(span);
                    index = next;
                    continue;
                }
            }
            '*' | '_' | '~' => {
                if let Some((end, width, style)) = emphasis(chars, index) {
                    flush(out, &mut current);
                    let mut child = base.clone();
                    child.strike |= style.strike;
                    child.bold |= style.bold;
                    child.italic |= style.italic;
                    let inner: Vec<char> = chars[index + width..end].to_vec();
                    collect(&inner, out, child);
                    index = end + width;
                    continue;
                }
            }
            _ => {}
        }
        current.text.push(c);
        index += 1;
    }
    flush(out, &mut current);
}

fn flush(out: &mut Vec<Span>, current: &mut Span) {
    if !current.text.is_empty() {
        out.push(current.clone());
    }
    current.text.clear();
}

/// The closing marker of an emphasis run, its width, and what it turns on.
fn emphasis(chars: &[char], at: usize) -> Option<(usize, usize, Span)> {
    let marker = chars[at];
    // `_` only marks emphasis at a word start, so `snake_case` stays plain.
    if marker == '_' && at > 0 && chars[at - 1].is_alphanumeric() {
        return None;
    }
    let mut width = 1;
    while at + width < chars.len() && chars[at + width] == marker && width < 2 {
        width += 1;
    }
    // A single `~` is a tilde, not strike-through.
    if marker == '~' && width < 2 {
        return None;
    }
    let style = Span {
        bold: marker != '~' && width == 2,
        italic: marker != '~' && width == 1,
        strike: marker == '~',
        ..Span::default()
    };
    let mut index = at + width;
    while index < chars.len() {
        if chars[index] == '\\' {
            index += 2;
            continue;
        }
        if chars[index] == marker && index > at + width && !chars[index - 1].is_whitespace() {
            let mut run = 0;
            while index + run < chars.len() && chars[index + run] == marker {
                run += 1;
            }
            let word_end = chars
                .get(index + width)
                .is_none_or(|c| !c.is_alphanumeric());
            if run >= width && (marker != '_' || word_end) {
                return Some((index, width, style));
            }
            index += run;
            continue;
        }
        index += 1;
    }
    None
}

/// `[label](target)` and `![alt](target)`, as the label, the target and where
/// the link ends.
fn link(chars: &[char], at: usize) -> Option<(String, String, usize)> {
    let mut depth = 0;
    let mut label_end = None;
    for (index, c) in chars.iter().enumerate().skip(at) {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    label_end = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let label_end = label_end?;
    if chars.get(label_end + 1) != Some(&'(') {
        return None;
    }
    let mut depth = 0;
    let mut close = None;
    for (index, c) in chars.iter().enumerate().skip(label_end + 1) {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    let label: String = chars[at + 1..label_end].iter().collect();
    let target: String = chars[label_end + 2..close].iter().collect();
    // An optional "title" after the target is dropped.
    let url = target.split_whitespace().next()?.to_string();
    let url = url.trim_matches(|c| c == '<' || c == '>').to_string();
    if url.is_empty() {
        return None;
    }
    Some((label, url, close + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_paragraphs_and_rules_split_into_blocks() {
        let blocks = blocks("# Title\n\nOne line\nand its continuation.\n\n---\n\n## Less");
        assert_eq!(
            blocks,
            vec![
                Block::Heading {
                    level: 1,
                    text: "Title".into()
                },
                Block::Paragraph("One line and its continuation.".into()),
                Block::Rule,
                Block::Heading {
                    level: 2,
                    text: "Less".into()
                },
            ]
        );
    }

    #[test]
    fn a_fenced_block_keeps_its_lines_and_language() {
        let blocks = blocks("```rust\nlet a = 1;\nlet b = 2;\n```\nafter");
        assert_eq!(
            blocks,
            vec![
                Block::Code {
                    language: "rust".into(),
                    text: "let a = 1;\nlet b = 2;".into()
                },
                Block::Paragraph("after".into()),
            ]
        );
    }

    #[test]
    fn bullets_numbered_lines_and_tasks_keep_their_nesting() {
        let blocks = blocks("- one\n  - [x] two\n\n1. first\n2. second");
        assert_eq!(
            blocks,
            vec![
                Block::Bullets(vec![
                    ListItem {
                        depth: 0,
                        task: None,
                        text: "one".into()
                    },
                    ListItem {
                        depth: 1,
                        task: Some(true),
                        text: "two".into()
                    },
                ]),
                Block::Numbered(vec![
                    ListItem {
                        depth: 0,
                        task: None,
                        text: "first".into()
                    },
                    ListItem {
                        depth: 0,
                        task: None,
                        text: "second".into()
                    },
                ]),
            ]
        );
    }

    #[test]
    fn quotes_join_their_lines() {
        assert_eq!(
            blocks("> one\n> two\n\nafter"),
            vec![
                Block::Quote("one two".into()),
                Block::Paragraph("after".into())
            ]
        );
    }

    #[test]
    fn inline_markdown_becomes_styled_spans() {
        let spans = spans("a **bold** _it_ ~~gone~~ `code` [link](https://example.com)");
        let find = |text: &str| spans.iter().find(|span| span.text == text).unwrap();
        assert!(find("bold").bold);
        assert!(find("it").italic);
        assert!(find("gone").strike);
        assert!(find("code").code);
        assert_eq!(
            find("link").link.as_deref(),
            Some("https://example.com")
        );
    }

    #[test]
    fn snake_case_and_lone_tildes_stay_plain() {
        let spans = spans("snake_case and ~about~ 3");
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert_eq!(spans[0].text, "snake_case and ~about~ 3");
    }

    #[test]
    fn an_escaped_marker_is_text() {
        assert_eq!(spans(r"\*plain\*")[0].text, "*plain*");
    }

    #[test]
    fn the_preview_drops_the_markers_of_the_first_line() {
        let note = Note {
            body: "\n## Chorus idea\nmore".into(),
            ..Note::default()
        };
        assert_eq!(note.preview(), "Chorus idea");
    }

    #[test]
    fn pages_are_created_updated_and_removed() {
        let mut notes = Notes::default();
        let id = notes.create("First".into(), None, 10);
        assert_eq!(notes.len(), 1);
        assert!(notes.update(&id, "Renamed".into(), "# Body".into(), 11));
        assert!(!notes.update(&id, "Renamed".into(), "# Body".into(), 12));
        assert_eq!(notes.get(&id).unwrap().updated_at, 11);
        assert!(notes.remove(&id));
        assert!(notes.is_empty());
    }

    #[test]
    fn a_note_about_a_subject_is_found_by_its_uri() {
        let mut notes = Notes::default();
        let id = notes.create(
            "Kid A".into(),
            Some(("spotify:album:kid-a".into(), "Kid A".into())),
            1,
        );
        assert_eq!(
            notes.for_subject("spotify:album:kid-a").map(|n| n.id.as_str()),
            Some(id.as_str())
        );
        assert!(notes.for_subject("spotify:album:other").is_none());
    }

    #[test]
    fn pages_survive_a_save_and_a_load() {
        let dir = std::env::temp_dir().join(format!("spotifast-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.json");
        let files = fastframe_file::Writer::new();

        let mut notes = Notes::default();
        let id = notes.create("One".into(), None, 7);
        notes.update(&id, "One".into(), "**Body**".into(), 8);
        notes.save(&files, &path);
        assert!(files.flush(std::time::Duration::from_secs(10)));

        let read = Notes::load(&path);
        assert_eq!(read.len(), 1);
        assert_eq!(read.get(&id).unwrap().body, "**Body**");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
