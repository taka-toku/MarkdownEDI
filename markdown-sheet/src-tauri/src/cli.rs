use pulldown_cmark::{
    html, CodeBlockKind, CowStr, Event, HeadingLevel, Options as CmarkOptions, Parser, Tag, TagEnd,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use syntect::highlighting::ThemeSet;
use syntect::html::highlighted_html_for_string;
use syntect::parsing::SyntaxSet;

const USAGE: &str = "\
Usage: MarkdownEDI <INPUT> -o <OUTPUT> [-r]

Convert Markdown to HTML without opening the GUI.
Conversion runs only when -o is given.

Arguments:
  <INPUT>               A .md/.markdown file, or a folder of Markdown files
  -o, --output <PATH>   Output file (file input) or output folder (folder input).
                        Required for conversion.
  -r, --recursive       Folder input: also convert files in subfolders,
                        mirroring their structure under the output folder
  -h, --help            Show this help

Launching with no arguments, or with a single .md path and no -o,
opens the GUI as before.";

const STYLE: &str = r#"
      body { font-family: "Meiryo", "メイリオ", sans-serif; font-size: 14px; line-height: 1.8; color: #333; max-width: 1100px; margin: 0 auto; padding: 1rem 2rem; }
      pre { background-color: #f6f8fa; padding: 16px; border-radius: 6px; overflow-x: auto; }
      code { font-family: "Consolas", monospace; font-size: 85%; background-color: rgba(175,184,193,0.2); padding: 0.2em 0.4em; border-radius: 6px; }
      pre code { background: none; padding: 0; }
      blockquote { border-left: 4px solid #dfe2e5; color: #6a737d; padding-left: 1em; margin-left: 0; }
      table { border-collapse: collapse; width: 100%; margin-bottom: 1rem; }
      th, td { border: 1px solid #dfe2e5; padding: 6px 13px; }
      th { background-color: #f6f8fa; }
      img { max-width: 100%; }
      h1 { border-bottom: 2px solid #e9d5ff; padding-bottom: 0.3em; color: #9333ea; }
      h2 { border-bottom: 1px solid #e9d5ff; padding-bottom: 0.3em; color: #a855f7; }
"#;

#[derive(Default)]
struct CliArgs {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    recursive: bool,
    help: bool,
}

/// Runs CLI mode when the arguments request it. Returns `None` to launch the GUI instead.
pub fn try_run(args: &[String]) -> Option<i32> {
    if !wants_cli(args) {
        return None;
    }
    attach_parent_console();
    Some(match parse_args(args) {
        Ok(cli) => run(cli),
        Err(msg) => {
            eprintln!("error: {msg}\n\n{USAGE}");
            2
        }
    })
}

/// A lone file path (no -o) stays a GUI launch. Folder input and -o/-r/-h select CLI mode.
fn wants_cli(args: &[String]) -> bool {
    args.iter().any(|a| {
        matches!(a.as_str(), "-o" | "--output" | "-r" | "--recursive" | "-h" | "--help")
            || a.starts_with("--output=")
            || Path::new(a).is_dir()
    })
}

fn parse_args(args: &[String]) -> Result<CliArgs, String> {
    let mut cli = CliArgs::default();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => cli.help = true,
            "-r" | "--recursive" => cli.recursive = true,
            "-o" | "--output" => {
                let value = iter.next().ok_or("-o requires a path")?;
                cli.output = Some(PathBuf::from(value));
            }
            s if s.starts_with("--output=") => {
                cli.output = Some(PathBuf::from(&s["--output=".len()..]));
            }
            s if s.starts_with('-') => return Err(format!("unknown option: {s}")),
            s => {
                if cli.input.is_some() {
                    return Err("only one input path is allowed".into());
                }
                cli.input = Some(PathBuf::from(s));
            }
        }
    }
    Ok(cli)
}

fn run(cli: CliArgs) -> i32 {
    if cli.help {
        println!("{USAGE}");
        return 0;
    }
    let Some(input) = cli.input else {
        eprintln!("error: no input path given\n\n{USAGE}");
        return 2;
    };
    let Some(output) = cli.output else {
        eprintln!("error: -o <OUTPUT> is required for conversion\n\n{USAGE}");
        return 2;
    };

    let jobs = if input.is_dir() {
        folder_jobs(&input, &output, cli.recursive)
    } else if input.is_file() {
        file_jobs(&input, &output)
    } else {
        Err(format!("input not found: {}", input.display()))
    };

    let jobs = match jobs {
        Ok(jobs) => jobs,
        Err(msg) => {
            eprintln!("error: {msg}");
            return 1;
        }
    };

    let (mut converted, mut failed) = (0usize, 0usize);
    for (src, dst) in &jobs {
        match convert_file(src, dst) {
            Ok(()) => {
                converted += 1;
                println!("{} -> {}", src.display(), dst.display());
            }
            Err(msg) => {
                failed += 1;
                eprintln!("error: {}: {msg}", src.display());
            }
        }
    }
    println!("Converted {converted} file(s), {failed} failed.");
    if failed > 0 {
        1
    } else {
        0
    }
}

type Job = (PathBuf, PathBuf);

fn file_jobs(input: &Path, output: &Path) -> Result<Vec<Job>, String> {
    if !is_markdown(input) {
        return Err(format!("not a Markdown file: {}", input.display()));
    }
    let dst = if output.is_dir() {
        let name = input.file_name().ok_or("invalid input file name")?;
        output.join(name).with_extension("html")
    } else {
        output.to_path_buf()
    };
    Ok(vec![(input.to_path_buf(), dst)])
}

fn folder_jobs(root: &Path, out_root: &Path, recursive: bool) -> Result<Vec<Job>, String> {
    let mut files = Vec::new();
    collect_markdown(root, recursive, &mut files)
        .map_err(|e| format!("failed to read {}: {e}", root.display()))?;
    files.sort();
    Ok(files
        .into_iter()
        .map(|src| {
            let rel = src.strip_prefix(root).unwrap_or(&src);
            let dst = out_root.join(rel).with_extension("html");
            (src, dst)
        })
        .collect())
}

fn collect_markdown(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let hidden = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if path.is_dir() {
            if recursive {
                collect_markdown(&path, true, out)?;
            }
        } else if is_markdown(&path) {
            out.push(path);
        }
    }
    Ok(())
}

fn convert_file(src: &Path, dst: &Path) -> Result<(), String> {
    let markdown = fs::read_to_string(src).map_err(|e| e.to_string())?;
    let title = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let document = document(&title, &render_body(&markdown));
    if let Some(parent) = dst.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(dst, document).map_err(|e| e.to_string())
}

/// Rendered body plus which embedded scripts the page needs.
#[derive(Default)]
struct Rendered {
    html: String,
    has_math: bool,
    has_mermaid: bool,
}

#[derive(Default)]
struct Flags {
    math: bool,
    mermaid: bool,
}

/// Renders GFM the way the preview does: tables, strikethrough, task lists, single
/// newlines as line breaks, math, Mermaid, and heading IDs. YAML front matter is removed.
fn render_body(markdown: &str) -> Rendered {
    let mut flags = Flags::default();
    let body = preprocess_math(strip_front_matter(markdown), &mut flags);
    let mut options = CmarkOptions::empty();
    options.insert(CmarkOptions::ENABLE_TABLES);
    options.insert(CmarkOptions::ENABLE_STRIKETHROUGH);
    options.insert(CmarkOptions::ENABLE_TASKLISTS);
    options.insert(CmarkOptions::ENABLE_FOOTNOTES);
    let events: Vec<Event> = Parser::new_ext(&body, options)
        .map(|event| match event {
            Event::SoftBreak => Event::HardBreak,
            other => other,
        })
        .collect();

    let transformed = transform(&events, &mut flags);
    let mut html = String::new();
    html::push_html(&mut html, transformed.into_iter());
    Rendered {
        html,
        has_math: flags.math,
        has_mermaid: flags.mermaid,
    }
}

fn transform<'a>(events: &[Event<'a>], flags: &mut Flags) -> Vec<Event<'a>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
            Event::Start(Tag::Heading { level, .. }) => {
                let end = find_end(events, i, |e| matches!(e, Event::End(TagEnd::Heading(_))));
                let inner = &events[i + 1..end];
                let tag = heading_tag(*level);
                let id = make_heading_id(&plain_text(inner));
                out.push(Event::Html(CowStr::from(format!("<{tag} id=\"{id}\">"))));
                out.extend(transform(inner, flags));
                out.push(Event::Html(CowStr::from(format!("</{tag}>"))));
                i = end + 1;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                let end = find_end(events, i, |e| matches!(e, Event::End(TagEnd::CodeBlock)));
                let code = plain_text(&events[i + 1..end]);
                out.push(Event::Html(CowStr::from(code_block_html(&lang, &code, flags))));
                i = end + 1;
            }
            other => {
                out.push(other.clone());
                i += 1;
            }
        }
    }
    out
}

fn find_end(events: &[Event], start: usize, is_end: impl Fn(&Event) -> bool) -> usize {
    (start + 1..events.len())
        .find(|&j| is_end(&events[j]))
        .unwrap_or(events.len())
}

fn plain_text(events: &[Event]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
            _ => None,
        })
        .collect()
}

fn heading_tag(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

/// Same rule as src/lib/headingId.ts: `heading-` + lowercase, drop symbols, spaces to `-`.
fn make_heading_id(text: &str) -> String {
    let mut id = String::from("heading-");
    let mut in_space = false;
    for c in text.to_lowercase().chars() {
        if c.is_whitespace() {
            if !in_space {
                id.push('-');
            }
            in_space = true;
            continue;
        }
        in_space = false;
        let keep = c.is_ascii_alphanumeric()
            || c == '_'
            || c == '-'
            || ('\u{3040}'..='\u{9fff}').contains(&c);
        if keep {
            id.push(c);
        }
    }
    id
}

fn code_block_html(lang: &str, code: &str, flags: &mut Flags) -> String {
    match lang.to_ascii_lowercase().as_str() {
        "mermaid" => {
            flags.mermaid = true;
            format!("<div class=\"mermaid\">{}</div>\n", escape_html(code))
        }
        "math" => {
            flags.math = true;
            format!(
                "<div class=\"math-block\" data-math=\"{}\"></div>\n",
                escape_html(code.trim())
            )
        }
        _ => highlight_code(lang, code),
    }
}

/// Highlights code with syntect (Sublime syntax definitions, inline colors). Unknown languages
/// and highlighting errors fall back to escaped plain text.
fn highlight_code(lang: &str, code: &str) -> String {
    static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();
    static THEMES: OnceLock<ThemeSet> = OnceLock::new();
    let syntaxes = SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines);
    let themes = THEMES.get_or_init(ThemeSet::load_defaults);
    let plain = || format!("<pre><code>{}</code></pre>\n", escape_html(code));

    let Some(syntax) = syntaxes.find_syntax_by_token(lang) else {
        return plain();
    };
    let Some(theme) = themes.themes.get("InspiredGitHub") else {
        return plain();
    };
    match highlighted_html_for_string(code, syntaxes, syntax, theme) {
        Ok(html) => html,
        Err(_) => plain(),
    }
}

/// Replaces `$$...$$` and `$...$` with placeholders before parsing, skipping code spans and
/// fences, like src/lib/mathPreprocess.ts. Runs on raw source so block math can span lines.
fn preprocess_math(text: &str, flags: &mut Flags) -> String {
    let mut out = String::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(pos) = rest.find('`') {
        plain.push_str(&rest[..pos]);
        let after = &rest[pos..];
        let code_len = if after.starts_with("```") {
            after[3..].find("```").map(|k| k + 6)
        } else {
            after[1..].find('`').filter(|&k| k > 0).map(|k| k + 2)
        };
        match code_len {
            Some(len) => {
                out.push_str(&replace_math(&plain, flags));
                plain.clear();
                out.push_str(&after[..len]);
                rest = &after[len..];
            }
            None => {
                plain.push('`');
                rest = &after[1..];
            }
        }
    }
    plain.push_str(rest);
    out.push_str(&replace_math(&plain, flags));
    out
}

fn replace_math(text: &str, flags: &mut Flags) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(pos) = rest.find('$') {
        let after = &rest[pos..];
        let mut hit: Option<(usize, String)> = None;
        if let Some(inner) = after.strip_prefix("$$") {
            if let Some(k) = inner.find('$') {
                if k > 0 && inner[k..].starts_with("$$") {
                    let html = format!(
                        "<div class=\"math-block\" data-math=\"{}\"></div>",
                        escape_html(inner[..k].trim())
                    );
                    hit = Some((k + 4, html));
                }
            }
        }
        if hit.is_none() {
            if let Some(inner) = after.strip_prefix('$') {
                if let Some(k) = inner.find('$') {
                    if k > 0 && !inner[..k].contains('\n') {
                        let html = format!(
                            "<span class=\"math-inline\" data-math=\"{}\"></span>",
                            escape_html(inner[..k].trim())
                        );
                        hit = Some((k + 2, html));
                    }
                }
            }
        }
        match hit {
            Some((len, html)) => {
                out.push_str(&rest[..pos]);
                out.push_str(&html);
                flags.math = true;
                rest = &rest[pos + len..];
            }
            None => {
                out.push_str(&rest[..pos + 1]);
                rest = &rest[pos + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}


fn strip_front_matter(text: &str) -> &str {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut pos = 0;
    let mut opened = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_end();
        if !opened {
            if trimmed != "---" {
                return text;
            }
            opened = true;
        } else if trimmed == "---" || trimmed == "..." {
            return &text[pos + line.len()..];
        }
        pos += line.len();
    }
    text
}

const KATEX_CSS: &str = include_str!("../assets/katex.min.css");
const KATEX_JS: &str = include_str!("../assets/katex.min.js");
const MERMAID_JS: &str = include_str!("../assets/mermaid.min.js");

/// KaTeX woff2 fonts (SIL OFL 1.1, see assets/fonts/LICENSE.txt), inlined as data URIs
/// so math renders the same offline. Browsers use woff2 first, so woff/ttf are not needed.
const KATEX_FONTS: &[(&str, &[u8])] = &[
    ("KaTeX_AMS-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_AMS-Regular.woff2")),
    ("KaTeX_Caligraphic-Bold.woff2", include_bytes!("../assets/fonts/KaTeX_Caligraphic-Bold.woff2")),
    ("KaTeX_Caligraphic-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Caligraphic-Regular.woff2")),
    ("KaTeX_Fraktur-Bold.woff2", include_bytes!("../assets/fonts/KaTeX_Fraktur-Bold.woff2")),
    ("KaTeX_Fraktur-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Fraktur-Regular.woff2")),
    ("KaTeX_Main-Bold.woff2", include_bytes!("../assets/fonts/KaTeX_Main-Bold.woff2")),
    ("KaTeX_Main-BoldItalic.woff2", include_bytes!("../assets/fonts/KaTeX_Main-BoldItalic.woff2")),
    ("KaTeX_Main-Italic.woff2", include_bytes!("../assets/fonts/KaTeX_Main-Italic.woff2")),
    ("KaTeX_Main-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Main-Regular.woff2")),
    ("KaTeX_Math-BoldItalic.woff2", include_bytes!("../assets/fonts/KaTeX_Math-BoldItalic.woff2")),
    ("KaTeX_Math-Italic.woff2", include_bytes!("../assets/fonts/KaTeX_Math-Italic.woff2")),
    ("KaTeX_SansSerif-Bold.woff2", include_bytes!("../assets/fonts/KaTeX_SansSerif-Bold.woff2")),
    ("KaTeX_SansSerif-Italic.woff2", include_bytes!("../assets/fonts/KaTeX_SansSerif-Italic.woff2")),
    ("KaTeX_SansSerif-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_SansSerif-Regular.woff2")),
    ("KaTeX_Script-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Script-Regular.woff2")),
    ("KaTeX_Size1-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Size1-Regular.woff2")),
    ("KaTeX_Size2-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Size2-Regular.woff2")),
    ("KaTeX_Size3-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Size3-Regular.woff2")),
    ("KaTeX_Size4-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Size4-Regular.woff2")),
    ("KaTeX_Typewriter-Regular.woff2", include_bytes!("../assets/fonts/KaTeX_Typewriter-Regular.woff2")),
];

/// KaTeX CSS with its font URLs replaced by inline data URIs.
fn katex_css() -> String {
    let mut css = KATEX_CSS.to_string();
    for (name, bytes) in KATEX_FONTS {
        let uri = format!("data:font/woff2;base64,{}", base64_encode(bytes));
        css = css.replace(&format!("url(fonts/{name})"), &format!("url({uri})"));
    }
    css
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[n as usize & 63] as char } else { '=' });
    }
    out
}

const MATH_INIT: &str = "<script>document.querySelectorAll('[data-math]').forEach(function (el) { katex.render(el.getAttribute('data-math'), el, { displayMode: el.classList.contains('math-block'), throwOnError: false }); });</script>\n";
const MERMAID_INIT: &str = "<script>mermaid.initialize({ startOnLoad: false, theme: 'default', flowchart: { htmlLabels: false }, sequence: { useMaxWidth: false } }); mermaid.run({ querySelector: '.mermaid' });</script>\n";

/// Builds the page. KaTeX and Mermaid are embedded only when the document uses them,
/// so the output works offline.
fn document(title: &str, rendered: &Rendered) -> String {
    let safe_title = escape_html(title);
    let mut head = String::new();
    let mut scripts = String::new();
    if rendered.has_math {
        head.push_str(&format!("    <style>{}</style>\n", katex_css()));
        scripts.push_str(&format!("<script>{KATEX_JS}</script>\n{MATH_INIT}"));
    }
    if rendered.has_mermaid {
        scripts.push_str(&format!("<script>{MERMAID_JS}</script>\n{MERMAID_INIT}"));
    }
    let body = &rendered.html;
    format!(
        "<!DOCTYPE html>\n<html lang=\"ja\">\n<head>\n    <meta charset=\"UTF-8\">\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n    <title>{safe_title}</title>\n    <style>{STYLE}</style>\n{head}</head>\n<body>{body}</body>\n{scripts}</html>\n"
    )
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// Release builds use the Windows GUI subsystem, which has no console. Attach to the
/// parent console (if any) so CLI output and exit codes reach the calling shell.
#[cfg(windows)]
fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}
