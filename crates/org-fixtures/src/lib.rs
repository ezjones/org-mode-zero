//! Synthetic Org fixtures: a seeded journal generator and a set of edge-case documents.
//! Pure functions returning `String`s; no I/O, no dependencies.

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len())]
    }
    fn uuid(&mut self) -> String {
        let (a, b, c) = (self.next(), self.next(), self.next());
        format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            a & 0xffff_ffff,
            b & 0xffff,
            c & 0xffff,
            (a >> 8) & 0xffff,
            (b << 16 | c) & 0xffff_ffff_ffff
        )
    }
}

const SENTENCES: &[&str] = &[
    "Hoy fue un día tranquilo y escribí durante la mañana.",
    "Today I walked to the market and bought bread and oranges.",
    "Me acordé de la canción que mi abuela cantaba en el jardín.",
    "The weather turned cold, so we stayed in and read.",
    "Tuve una reunión larga sobre el proyecto; nada quedó decidido.",
    "I should write down the plan before I forget the details.",
    "Mañana voy a llamar a mi hermano y a Begoña.",
    "A quiet evening: tea, a little music, and some thinking.",
    "El niño preguntó por qué el cielo cambia de color al atardecer.",
    "Notes on the book: the second chapter is the strongest one.",
    "Pasé la tarde ordenando papeles y encontré cartas viejas.",
    "Not much happened, but it felt like a good day anyway.",
];
const WORDS: &[&str] = &[
    "viaje", "trabajo", "idea", "sueño", "garden", "meeting", "reading", "música", "cocina",
    "plan", "café", "montaña", "letter", "walk", "año", "señal",
];
const MONTHS: &[&str] = &[
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

fn paragraph(r: &mut Lcg, out: &mut String) {
    for _ in 0..1 + r.below(4) {
        out.push_str(r.pick(SENTENCES));
        out.push(' ');
    }
    out.pop();
    out.push_str("\n\n");
}

fn extras(r: &mut Lcg, out: &mut String, ids: &mut Vec<String>) {
    if r.below(5) == 0 && !ids.is_empty() {
        let id = ids[r.below(ids.len())].clone();
        out.push_str(&format!("See [[id:{id}][{}]] for context.\n\n", r.pick(WORDS)));
    }
    if r.below(12) == 0 {
        out.push_str("| item | qty | nota |\n|------+-----+------|\n");
        for _ in 0..1 + r.below(3) {
            out.push_str(&format!("| {} | {} | {} |\n", r.pick(WORDS), r.below(20), r.pick(WORDS)));
        }
        out.push('\n');
    }
    if r.below(15) == 0 {
        out.push_str("#+begin_src sh\necho \"hola\"\n# * not a headline\n#+end_src\n\n");
    }
}

fn node(r: &mut Lcg, out: &mut String, ids: &mut Vec<String>, level: usize, title: &str, tags: &str) {
    out.push_str(&"*".repeat(level));
    out.push(' ');
    out.push_str(title);
    out.push_str(tags);
    out.push('\n');
    if r.below(6) == 0 {
        let id = r.uuid();
        out.push_str(&format!(":PROPERTIES:\n:ID:       {id}\n:END:\n"));
        ids.push(id);
    }
    paragraph(r, out);
    extras(r, out, ids);
}

/// A deterministic synthetic journal of about `target_bytes` bytes: years at level 1, dated
/// entries at level 2, with nested levels 3 to 5, accents, IDs, id links, tables and source blocks.
/// Generation stops at the first entry boundary past `target_bytes`.
pub fn journal(target_bytes: usize, seed: u64) -> String {
    let mut r = Lcg(seed ^ 0x9e37_79b9_7f4a_7c15);
    let mut out = String::with_capacity(target_bytes + 8192);
    let mut ids: Vec<String> = Vec::new();
    let mut year = 2005;
    let mut entry = 0usize;
    out.push_str("#+TITLE: Diario\n#+STARTUP: overview\n\n");
    while out.len() < target_bytes {
        if entry % 60 == 0 {
            if entry > 0 {
                year += 1;
            }
            out.push_str(&format!("* {year}\n"));
        }
        entry += 1;
        let tags = if r.below(10) == 0 { "   :important:" } else { "" };
        let title = format!("{} {}, {year}", r.pick(MONTHS), 1 + r.below(28));
        node(&mut r, &mut out, &mut ids, 2, &title, tags);
        for _ in 0..1 + r.below(2) {
            let t = format!("{} {}", r.pick(WORDS), r.pick(WORDS));
            node(&mut r, &mut out, &mut ids, 3, &t, "");
            for _ in 0..1 + r.below(2) {
                let t = format!("{} {}", r.pick(WORDS), r.pick(WORDS));
                let tags = if r.below(8) == 0 { "  :nota:" } else { "" };
                node(&mut r, &mut out, &mut ids, 4, &t, tags);
                if r.below(10) == 0 {
                    let t = r.pick(WORDS).to_string();
                    node(&mut r, &mut out, &mut ids, 5, &t, "");
                }
            }
        }
    }
    out
}

/// Named edge-case documents covering CRLF, BOM, missing final newline, headline lookalikes,
/// very deep levels, custom TODO keywords, and empty / headline-less files.
pub fn edge_cases() -> Vec<(&'static str, String)> {
    let crlf = "#+TITLE: crlf\r\n* TODO First   :a:b:\r\nbody one\r\n** Child :c:\r\nbody two\r\n* Second\r\n".to_string();
    let bom = "\u{FEFF}* Heading\nbody\n** Child\n".to_string();
    let no_final = "* One\nbody\n** Last".to_string();
    let lookalikes = [
        "*bold* text",
        "* Real one",
        "***",
        "* Real two",
        " * indented",
        "* Real three",
        "*\tTab",
        "* Real four",
        "#+begin_example",
        ",* escaped",
        "#+end_example",
        "* Real five",
        "",
    ]
    .join("\n");
    let mut deep = String::new();
    for n in 1..=40 {
        deep.push_str(&format!("{} h{n}\n", "*".repeat(n)));
    }
    let custom = "#+TODO: NEXT WAIT(w@) | DONE(d) CANCELLED\n#+TODO: BUG | FIXED\n\n* NEXT Task\n* BUG Defect\n* FIXED Done defect\n".to_string();
    let preamble = "#+TITLE: Only preamble\n#+AUTHOR: nobody\n\nJust some text, no headlines.\n".to_string();
    vec![
        ("crlf", crlf),
        ("bom", bom),
        ("no-final-newline", no_final),
        ("lookalikes", lookalikes),
        ("deep", deep),
        ("custom-todo", custom),
        ("empty", String::new()),
        ("preamble-only", preamble),
    ]
}

/// One `* Heading` followed by prose paragraphs (links, emphasis) to about `target_bytes`; no further headings.
pub fn big_section(target_bytes: usize, seed: u64) -> String {
    let mut r = Lcg(seed ^ 0x5851_f42d_4c95_7f2d);
    let mut out = String::with_capacity(target_bytes + 1024);
    out.push_str("* Big section\n");
    while out.len() < target_bytes {
        for _ in 0..1 + r.below(4) {
            out.push_str(r.pick(SENTENCES));
            out.push(' ');
            match r.below(4) {
                0 => out.push_str(&format!("See [[https://example.org/{}][{}]] and *{}* too. ", r.below(1000), r.pick(WORDS), r.pick(WORDS))),
                1 => out.push_str(&format!("It was /{}/ and ={}= at https://example.org/{}. ", r.pick(WORDS), r.pick(WORDS), r.below(1000))),
                _ => {}
            }
        }
        out.pop();
        out.push_str("\n\n");
    }
    out
}

/// One heading, then a single line of `bytes` bytes with links and emphasis.
pub fn long_line(bytes: usize) -> String {
    let mut r = Lcg(0x1234_5678);
    let mut line = String::with_capacity(bytes + 256);
    while line.len() < bytes {
        line.push_str(r.pick(SENTENCES));
        line.push(' ');
        match r.below(3) {
            0 => line.push_str(&format!("[[https://example.org/{}][{}]] ", r.below(1000), r.pick(WORDS))),
            1 => line.push_str(&format!("*{}* /{}/ ", r.pick(WORDS), r.pick(WORDS))),
            _ => {}
        }
    }
    let mut cut = bytes;
    while !line.is_char_boundary(cut) {
        cut -= 1;
    }
    line.truncate(cut);
    // A cut inside markup is plain text; the line stays a single paragraph line.
    format!("* Long\n{line}\n")
}

const PROSE: &[&str] = &[
    "the", "a", "and", "of", "to", "in", "she", "he", "they", "was", "had", "said", "river", "lantern",
    "harbor", "quiet", "morning", "letter", "garden", "window", "slowly", "again", "never", "old",
    "road", "winter", "voice", "house", "waited", "walked", "remembered", "candle", "orchard",
    "stranger", "café", "mañana", "light", "stone", "bridge", "evening",
];

/// A made-up sentence of `words` words, capitalised and ending in a period.
fn sentence(r: &mut Lcg, words: usize, out: &mut String) {
    for i in 0..words {
        let word = r.pick(PROSE);
        if i == 0 {
            let mut chars = word.chars();
            out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
            out.push_str(chars.as_str());
        } else {
            out.push(' ');
            out.push_str(word);
        }
    }
    out.push('.');
}

/// A deterministic made-up novel of about `words` words: a title and author, a `:frontmatter:`
/// dedication, and level-1 chapters of about 4,000 words, each with one scene break and one
/// footnote.
pub fn novel(words: usize, seed: u64) -> String {
    let mut r = Lcg(seed ^ 0x2545_f491_4f6c_dd1d);
    let mut out = String::with_capacity(words * 7 + 1024);
    out.push_str("#+TITLE: The Lantern Road\n#+AUTHOR: A. N. Author\n\n");
    out.push_str("* Dedication :frontmatter:\nFor those who waited by the window.\n\n");
    let chapters = ((words + 2000) / 4000).max(1);
    let per_chapter = words / chapters;
    for chapter in 1..=chapters {
        out.push_str(&format!("* Chapter {chapter}\n"));
        let (mut written, mut broken, mut noted) = (0, false, false);
        loop {
            // One paragraph of a few sentences.
            for _ in 0..2 + r.below(5) {
                let n = 6 + r.below(14);
                sentence(&mut r, n, &mut out);
                written += n;
                out.push(' ');
            }
            out.pop();
            if !noted {
                out.push_str(&format!("[fn:{chapter}]"));
                noted = true;
            }
            out.push_str("\n\n");
            // Indented: at column 0 it would be a heading.
            if !broken && written >= per_chapter / 2 {
                out.push_str("  * * *\n\n");
                broken = true;
            }
            if written >= per_chapter {
                break;
            }
        }
        out.push_str(&format!("[fn:{chapter}] "));
        sentence(&mut r, 8, &mut out);
        out.push_str("\n\n");
    }
    out
}

/// One random edit of `text`, as a byte range to replace and its replacement: an insert (empty
/// range) of a short snippet at a char boundary, or a removal of 1 to 200 bytes (empty string).
/// Deterministic in `state`, which is advanced. A leading BOM is never touched, and the snippets
/// use `\r\n` when `text` holds CRLF line endings.
pub fn random_edit(text: &str, state: &mut u64) -> (std::ops::Range<usize>, String) {
    const SNIPPETS: [&str; 10] = [
        "x",
        "\n",
        "* ",
        "** h\n",
        ":PROPERTIES:\n:ID: q\n:END:\n",
        "#+begin_src\n",
        "#+end_src\n",
        ":LOGBOOK:\n",
        ":END:\n",
        "#+TODO: T | D\n",
    ];
    let mut r = Lcg(*state);
    let min = if text.starts_with('\u{FEFF}') { '\u{FEFF}'.len_utf8() } else { 0 };
    let mut pos = min + r.below(text.len() - min + 1);
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    let removal = pos < text.len() && r.below(3) == 0;
    let out = if removal {
        let mut end = (pos + 1 + r.below(200)).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        (pos..end, String::new())
    } else {
        let s = r.pick(&SNIPPETS);
        let s = if text.contains("\r\n") { s.replace('\n', "\r\n") } else { s.to_string() };
        (pos..pos, s)
    };
    *state = r.0;
    out
}
